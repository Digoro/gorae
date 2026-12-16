//! Windows 127.0.0.1:<port> → 배포판 안 dockerd 유닉스 소켓 중계.
//!
//! WSL의 localhost 포워딩(wslrelay)은 TCP half-close를 지원하지 않아 `docker run`/`exec` 출력이 잘린다.
//! (docs/rootfs.md 참고) 그래서 Gorae가 Windows 쪽 포트를 직접 열고, 연결마다
//! `wsl.exe --exec /usr/local/bin/gorae-relay`를 자식 프로세스로 띄워 `/var/run/docker.sock`에 잇는다.
//! 클라이언트가 송신을 닫으면 중계는 소켓의 쓰기 쪽만 닫고, 엔진 응답은 끝까지 전달한다.
//!
//! wsl.exe 실행에 연결마다 ~100ms가 걸리므로 미리 띄워 둔 연결 풀을 쓴다.
//! 풀은 연결을 꺼낼 때만 다시 채우고(유휴 중 프로세스를 새로 띄우지 않음),
//! 오래된 연결은 dockerd가 닫기 전에 버린다.

use std::collections::VecDeque;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::process::Child;
use tokio::task::JoinSet;

use super::error::{EngineError, ErrorKind};
use super::wsl;

/// 배포판 안 중계기(tools/gorae-relay). 인자 없이 /var/run/docker.sock에 연결한다.
/// socat 대신 쓰는 이유: wsl.exe는 프로세스가 끝나야 stdout EOF를 전달하는데, socat은 엔진이 먼저 닫아도
/// stdin이 열려 있으면 끝나지 않아 `docker run -i`가 멈춘다. gorae-relay는 엔진이 닫으면 바로 끝난다. (docs/rootfs.md)
const RELAY_PROGRAM: &str = "/usr/local/bin/gorae-relay";

#[derive(Debug, Clone, Copy)]
pub struct PoolOptions {
    /// 미리 띄워 둘 연결 수.
    pub size: usize,
    /// 풀 연결의 최대 유휴 시간. dockerd가 요청 없는 연결을 닫기 전에 버려야 한다.
    pub max_idle: Duration,
}

impl Default for PoolOptions {
    fn default() -> Self {
        Self { size: 2, max_idle: Duration::from_secs(60) }
    }
}

/// 실행 중인 중계. drop하거나 `stop()`하면 리스너와 모든 연결을 닫는다.
pub struct Relay {
    port: u16,
    pool: Arc<Pool>,
    accept_task: tokio::task::JoinHandle<()>,
}

impl Relay {
    /// 127.0.0.1:<port>에 리스너를 시작한다. 풀은 꺼진 상태로 시작한다(엔진이 뜬 뒤 `enable_pool`).
    pub async fn start(port: u16, pool_options: PoolOptions) -> Result<Self, EngineError> {
        let listener = TcpListener::bind(("127.0.0.1", port)).await.map_err(|e| bind_error(port, &e))?;
        let pool = Arc::new(Pool::new(pool_options));
        let accept_pool = pool.clone();
        let accept_task = tokio::spawn(async move { accept_loop(listener, accept_pool).await });
        tracing::info!(port, "중계 시작");
        Ok(Self { port, pool, accept_task })
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    /// 엔진이 응답하기 시작한 뒤에 켠다. (엔진이 뜨기 전에 미리 띄운 연결은 바로 실패하므로)
    pub fn enable_pool(&self) {
        self.pool.enabled.store(true, Ordering::SeqCst);
        Pool::refill(&self.pool);
    }

    /// 풀에 대기 중인 연결 수(진단/테스트용).
    pub fn pooled(&self) -> usize {
        self.pool.entries.lock().unwrap().len()
    }

    pub fn stop(self) {
        drop(self);
    }
}

impl Drop for Relay {
    fn drop(&mut self) {
        // accept 루프를 멈추면 그 안의 JoinSet이 drop되어 진행 중인 연결 작업이 모두 중단된다.
        // 자식 프로세스는 kill_on_drop으로 정리된다.
        self.accept_task.abort();
        self.pool.close();
        tracing::info!(port = self.port, "중계 중지");
    }
}

fn bind_error(port: u16, e: &std::io::Error) -> EngineError {
    match e.kind() {
        std::io::ErrorKind::AddrInUse => EngineError::new(ErrorKind::PortInUse(port), e.to_string()),
        // WSAEACCES(10013): Hyper-V 등이 예약한 포트 범위
        std::io::ErrorKind::PermissionDenied => EngineError::new(ErrorKind::PortReserved(port), e.to_string()),
        _ => EngineError::new(ErrorKind::Other, format!("127.0.0.1:{port} 리스너 실패: {e}")),
    }
}

static NEXT_CONN_ID: AtomicU64 = AtomicU64::new(1);

async fn accept_loop(listener: TcpListener, pool: Arc<Pool>) {
    let mut conns = JoinSet::new();
    loop {
        tokio::select! {
            accepted = listener.accept() => match accepted {
                Ok((sock, _)) => {
                    let pool = pool.clone();
                    conns.spawn(async move {
                        let id = NEXT_CONN_ID.fetch_add(1, Ordering::Relaxed);
                        if let Err(e) = handle_connection(sock, pool, id).await {
                            tracing::warn!(id, error = %e, "중계 연결 오류");
                        }
                    });
                }
                Err(e) => {
                    // 일시적 오류(리소스 부족 등)는 잠깐 쉬고 계속한다.
                    tracing::warn!(error = %e, "accept 실패");
                    tokio::time::sleep(Duration::from_millis(100)).await;
                }
            },
            // 끝난 연결 작업을 거두어 JoinSet이 커지지 않게 한다.
            Some(_) = conns.join_next(), if !conns.is_empty() => {}
        }
    }
}

async fn handle_connection(sock: TcpStream, pool: Arc<Pool>, id: u64) -> std::io::Result<()> {
    let t0 = Instant::now();
    sock.set_nodelay(true)?;
    let (mut child, pooled) = Pool::take(&pool)?;
    let mut cin = child.stdin.take().expect("stdin piped");
    let mut cout = child.stdout.take().expect("stdout piped");
    let (mut rd, mut wr) = sock.into_split();

    // 중계기가 stderr에 쓰면(예: 소켓이 아직 없음) 그 첫 덩어리를 받는다. wsl.exe는 stdin이 열려 있으면
    // 중계기가 끝난 뒤에도 stdout을 닫지 않을 수 있어서, 이 신호가 없으면 클라이언트가 한참 기다리게 된다.
    let (err_tx, mut err_rx) = tokio::sync::oneshot::channel::<String>();
    if let Some(mut cerr) = child.stderr.take() {
        tokio::spawn(async move {
            let mut buf = vec![0u8; 2048];
            let n = cerr.read(&mut buf).await.unwrap_or(0);
            let text = clean_stderr(&buf[..n]);
            if !text.is_empty() {
                let _ = err_tx.send(text);
            }
        });
    }

    // 클라이언트 → 엔진. create 요청의 Windows 경로를 고치며 복사한다(pathfix.rs).
    // 클라이언트가 송신을 닫으면(EOF) 자식 stdin만 닫는다(half-close 보존).
    let up = async move {
        let r = super::pathfix::forward_requests(&mut rd, &mut cin).await;
        let _ = cin.shutdown().await;
        drop(cin);
        r
    };
    // 엔진 → 클라이언트. 엔진 쪽이 끝나면 클라이언트로 FIN을 보낸다.
    let down = async move {
        let r = tokio::io::copy(&mut cout, &mut wr).await;
        let _ = wr.shutdown().await;
        r
    };
    let relay_error = async {
        match (&mut err_rx).await {
            Ok(text) => text,
            Err(_) => std::future::pending().await, // 오류 출력 없이 끝났다
        }
    };
    let mut stderr = String::new();
    let (sent, received, up_err, down_err) = tokio::select! {
        (u, d) = async { tokio::join!(up, down) } => {
            (u.as_ref().copied().unwrap_or(0), d.as_ref().copied().unwrap_or(0), u.err(), d.err())
        }
        text = relay_error => {
            // 위 두 작업이 drop되면서 클라이언트 소켓이 닫힌다.
            stderr = text;
            (0, 0, None, None)
        }
    };
    // 양쪽이 끝나면 자식은 곧 종료한다. 남아 있으면 정리한다.
    let status = match tokio::time::timeout(Duration::from_secs(2), child.wait()).await {
        Ok(Ok(status)) => Some(status),
        _ => {
            let _ = child.kill().await;
            None
        }
    };
    if stderr.is_empty() {
        stderr = err_rx.try_recv().unwrap_or_default();
    }
    let ms = t0.elapsed().as_millis() as u64;
    // 엔진에서 한 바이트도 못 받았거나 중계기가 오류를 출력했으면 원인을 남긴다(평소에는 조용).
    if received == 0 || !stderr.is_empty() {
        tracing::warn!(
            id, pooled, sent, received, ms,
            exit = ?status.and_then(|s| s.code()),
            stderr = %stderr,
            up_err = ?up_err, down_err = ?down_err,
            "중계 연결에서 응답을 받지 못했거나 중계기가 오류를 냈습니다"
        );
    } else {
        tracing::trace!(id, pooled, sent, received, ms, "중계 연결 종료");
    }
    Ok(())
}

/// 자식의 stderr 바이트를 문자열로. wsl.exe 자체 메시지는 UTF-16이라 NUL을 걷어 낸다.
fn clean_stderr(bytes: &[u8]) -> String {
    let b: Vec<u8> = bytes.iter().copied().filter(|&c| c != 0).collect();
    String::from_utf8_lossy(&b).trim().to_string()
}

/// 중계의 자식 프로세스: `wsl.exe -d gorae -u root --exec /usr/local/bin/gorae-relay`
fn spawn_relay() -> std::io::Result<Child> {
    wsl::command(wsl::exec_args(RELAY_PROGRAM, std::iter::empty::<&str>()))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
}

struct Pooled {
    id: u64,
    child: Child,
    born: Instant,
}

struct Pool {
    options: PoolOptions,
    enabled: AtomicBool,
    closed: AtomicBool,
    refilling: AtomicBool,
    entries: Mutex<VecDeque<Pooled>>,
}

static NEXT_POOL_ID: AtomicU64 = AtomicU64::new(1);

impl Pool {
    fn new(options: PoolOptions) -> Self {
        Self {
            options,
            enabled: AtomicBool::new(false),
            closed: AtomicBool::new(false),
            refilling: AtomicBool::new(false),
            entries: Mutex::new(VecDeque::new()),
        }
    }

    /// 쓸 수 있는 연결 하나를 꺼낸다. 풀에 없으면 새로 띄운다. 반환값의 bool은 풀에서 꺼냈는지.
    fn take(pool: &Arc<Pool>) -> std::io::Result<(Child, bool)> {
        let found = {
            let mut entries = pool.entries.lock().unwrap();
            let mut found = None;
            while let Some(mut e) = entries.pop_front() {
                let fresh = e.born.elapsed() < pool.options.max_idle;
                let alive = matches!(e.child.try_wait(), Ok(None));
                if fresh && alive {
                    found = Some(e.child);
                    break;
                }
                // 오래됐거나 이미 끝난 연결은 버린다(drop 시 kill).
            }
            found
        };
        Pool::refill(pool);
        match found {
            Some(child) => Ok((child, true)),
            None => Ok((spawn_relay()?, false)),
        }
    }

    /// 풀을 목표 크기까지 채운다. 이미 채우는 중이면 아무것도 하지 않는다.
    fn refill(pool: &Arc<Pool>) {
        if !pool.enabled.load(Ordering::SeqCst) || pool.closed.load(Ordering::SeqCst) {
            return;
        }
        if pool.refilling.swap(true, Ordering::SeqCst) {
            return;
        }
        let pool = pool.clone();
        tokio::spawn(async move {
            loop {
                if pool.closed.load(Ordering::SeqCst) || pool.entries.lock().unwrap().len() >= pool.options.size {
                    break;
                }
                match spawn_relay() {
                    Ok(child) => {
                        let id = NEXT_POOL_ID.fetch_add(1, Ordering::Relaxed);
                        pool.entries.lock().unwrap().push_back(Pooled { id, child, born: Instant::now() });
                        Pool::schedule_expiry(&pool, id);
                    }
                    Err(e) => {
                        tracing::warn!(error = %e, "풀 연결 생성 실패");
                        break;
                    }
                }
            }
            pool.refilling.store(false, Ordering::SeqCst);
        });
    }

    /// max_idle 뒤에 그 연결이 아직 풀에 있으면 버린다. 다시 채우지는 않는다(유휴 중 프로세스 생성 없음).
    fn schedule_expiry(pool: &Arc<Pool>, id: u64) {
        let weak = Arc::downgrade(pool);
        let after = pool.options.max_idle;
        tokio::spawn(async move {
            tokio::time::sleep(after).await;
            if let Some(pool) = weak.upgrade() {
                pool.entries.lock().unwrap().retain(|e| e.id != id);
            }
        });
    }

    fn close(&self) {
        self.closed.store(true, Ordering::SeqCst);
        self.entries.lock().unwrap().clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn port_in_use_is_reported() {
        let holder = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = holder.local_addr().unwrap().port();
        let err = Relay::start(port, PoolOptions::default()).await.err().expect("bind must fail");
        assert_eq!(err.kind, ErrorKind::PortInUse(port));
    }

    #[tokio::test]
    async fn starts_and_stops_listener() {
        // 빈 포트를 얻어 중계를 열고 닫는다. 실제 wsl.exe는 연결이 들어와야 실행되므로 여기서는 띄우지 않는다.
        let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let relay = Relay::start(port, PoolOptions::default()).await.unwrap();
        assert_eq!(relay.pooled(), 0);
        relay.stop();
        // 리스너가 닫혔으므로 같은 포트를 다시 열 수 있어야 한다.
        tokio::time::sleep(Duration::from_millis(50)).await;
        let again = std::net::TcpListener::bind(("127.0.0.1", port));
        assert!(again.is_ok());
    }
}
