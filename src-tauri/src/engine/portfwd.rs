//! 게시 포트 포워딩: Windows `127.0.0.1:<포트>` → 배포판 IP `<포트>`.
//!
//! WSL의 localhost 포워딩은 환경에 따라 동작하지 않는다(이 경우 `-p 5433:5432`로 게시해도 Windows에서 안 열린다).
//! 그래서 Gorae가 게시 포트마다 Windows 쪽 리스너를 직접 열고, 접속이 오면 배포판 IP로 TCP를 그대로 이어 준다.
//! 프로세스를 새로 띄우지 않는다: 포트마다 tokio 태스크 하나, 접속마다 소켓 하나다.
//!
//! 이미 그 포트를 WSL 포워딩이나 다른 프로그램이 쓰고 있으면(`AddrInUse`) 오류로 보지 않고 넘어간다.

use std::collections::{BTreeSet, HashMap};
use std::future::Future;
use std::net::Ipv4Addr;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use tokio::io::AsyncWriteExt;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Mutex;
use tokio::task::JoinHandle;

use super::wsl;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);

/// 배포판 IP를 구하는 함수. 운영에서는 `wsl::distro_ip`, 테스트에서는 고정 주소.
pub type Resolver = Arc<dyn Fn() -> Pin<Box<dyn Future<Output = Option<Ipv4Addr>> + Send>> + Send + Sync>;

pub fn wsl_resolver() -> Resolver {
    Arc::new(|| {
        Box::pin(async {
            match wsl::distro_ip().await {
                Ok(ip) => Some(ip),
                Err(e) => {
                    tracing::warn!(error = %e.detail, "배포판 IP를 구하지 못했습니다");
                    None
                }
            }
        })
    })
}

/// 열려 있는 포트와 원하는 포트를 비교해 (열 포트, 닫을 포트)를 돌려준다.
pub fn diff(open: &BTreeSet<u16>, wanted: &BTreeSet<u16>) -> (Vec<u16>, Vec<u16>) {
    (wanted.difference(open).copied().collect(), open.difference(wanted).copied().collect())
}

/// 배포판 IP 캐시. 연결이 실패하면 버리고 다시 구한다(WSL을 다시 시작하면 IP가 바뀐다).
struct Target {
    resolver: Resolver,
    ip: Mutex<Option<Ipv4Addr>>,
}

impl Target {
    async fn get(&self, refresh: bool) -> Option<Ipv4Addr> {
        let mut cached = self.ip.lock().await;
        if refresh || cached.is_none() {
            *cached = (self.resolver)().await;
        }
        *cached
    }
}

pub struct PortForwarder {
    target: Arc<Target>,
    listeners: HashMap<u16, JoinHandle<()>>,
}

impl PortForwarder {
    pub fn new(resolver: Resolver) -> Self {
        Self { target: Arc::new(Target { resolver, ip: Mutex::new(None) }), listeners: HashMap::new() }
    }

    /// 지금 열려 있는 포트.
    pub fn open_ports(&self) -> BTreeSet<u16> {
        self.listeners.keys().copied().collect()
    }

    /// 열린 리스너를 `wanted`에 맞춘다. 바인드에 실패한 포트는 열린 것으로 치지 않아 다음 호출에서 다시 시도한다.
    pub async fn reconcile(&mut self, wanted: &BTreeSet<u16>) {
        let (to_open, to_close) = diff(&self.open_ports(), wanted);
        for port in to_close {
            if let Some(task) = self.listeners.remove(&port) {
                task.abort();
                tracing::info!(port, "포트 포워딩 닫음");
            }
        }
        for port in to_open {
            match TcpListener::bind(("127.0.0.1", port)).await {
                Ok(listener) => {
                    let target = self.target.clone();
                    self.listeners.insert(port, tokio::spawn(accept_loop(listener, port, target)));
                    tracing::info!(port, "포트 포워딩 시작");
                }
                Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => {
                    tracing::debug!(port, "이미 다른 곳에서 쓰는 포트라서 포워딩하지 않습니다");
                }
                Err(e) => tracing::warn!(port, error = %e, "포트 포워딩을 열지 못했습니다"),
            }
        }
    }

    pub fn close_all(&mut self) {
        for (_, task) in self.listeners.drain() {
            task.abort();
        }
    }
}

impl Drop for PortForwarder {
    fn drop(&mut self) {
        self.close_all();
    }
}

async fn accept_loop(listener: TcpListener, port: u16, target: Arc<Target>) {
    loop {
        match listener.accept().await {
            Ok((sock, _)) => {
                let target = target.clone();
                tokio::spawn(async move {
                    if let Err(e) = forward(sock, port, &target).await {
                        tracing::debug!(port, error = %e, "포워딩 연결 종료");
                    }
                });
            }
            Err(e) => {
                tracing::warn!(port, error = %e, "accept 실패");
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        }
    }
}

async fn connect(target: &Target, port: u16, refresh: bool) -> std::io::Result<TcpStream> {
    let ip = target.get(refresh).await.ok_or_else(|| std::io::Error::other("배포판 IP를 알 수 없습니다"))?;
    tokio::time::timeout(CONNECT_TIMEOUT, TcpStream::connect((ip, port)))
        .await
        .map_err(|_| std::io::Error::new(std::io::ErrorKind::TimedOut, format!("{ip}:{port} 연결 시간 초과")))?
}

async fn forward(mut client: TcpStream, port: u16, target: &Target) -> std::io::Result<()> {
    // 첫 시도가 실패하면 IP가 바뀌었을 수 있으니 다시 구해서 한 번 더 시도한다.
    let mut upstream = match connect(target, port, false).await {
        Ok(s) => s,
        Err(_) => connect(target, port, true).await?,
    };
    client.set_nodelay(true)?;
    upstream.set_nodelay(true)?;
    // 한쪽이 송신을 닫아도(half-close) 나머지 방향은 끝까지 전달한다.
    let r = tokio::io::copy_bidirectional(&mut client, &mut upstream).await.map(|_| ());
    let _ = client.shutdown().await;
    let _ = upstream.shutdown().await;
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    fn set(v: &[u16]) -> BTreeSet<u16> {
        v.iter().copied().collect()
    }

    #[test]
    fn diff_opens_new_and_closes_removed() {
        let (open, close) = diff(&set(&[5433, 8080]), &set(&[5433, 5050]));
        assert_eq!(open, vec![5050]);
        assert_eq!(close, vec![8080]);
        let (open, close) = diff(&set(&[]), &set(&[]));
        assert!(open.is_empty() && close.is_empty());
    }

    fn free_port() -> u16 {
        std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
    }

    /// "배포판" 역할을 127.0.0.2에서 하는 에코 서버. 받은 데이터를 대문자로 돌려주고, 송신이 닫히면 `끝`을 붙여 닫는다.
    async fn fake_distro(port: u16) {
        let l = TcpListener::bind(("127.0.0.2", port)).await.unwrap();
        tokio::spawn(async move {
            loop {
                let (mut s, _) = l.accept().await.unwrap();
                tokio::spawn(async move {
                    let mut buf = Vec::new();
                    s.read_to_end(&mut buf).await.unwrap();
                    buf.make_ascii_uppercase();
                    buf.extend_from_slice("끝".as_bytes());
                    s.write_all(&buf).await.unwrap();
                });
            }
        });
    }

    fn fixed(ip: Ipv4Addr) -> Resolver {
        Arc::new(move || Box::pin(async move { Some(ip) }))
    }

    #[tokio::test]
    async fn relays_with_half_close_and_follows_reconcile() {
        let port = free_port();
        fake_distro(port).await;
        let mut fwd = PortForwarder::new(fixed(Ipv4Addr::new(127, 0, 0, 2)));
        fwd.reconcile(&set(&[port])).await;
        assert_eq!(fwd.open_ports(), set(&[port]));

        let mut c = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        c.write_all(b"hello").await.unwrap();
        c.shutdown().await.unwrap(); // half-close: 보낼 것은 끝, 응답은 계속 받는다
        let mut got = Vec::new();
        c.read_to_end(&mut got).await.unwrap();
        assert_eq!(String::from_utf8(got).unwrap(), "HELLO끝");

        // 원하는 목록에서 빠지면 리스너가 닫히고 포트를 다시 쓸 수 있다.
        fwd.reconcile(&set(&[])).await;
        assert!(fwd.open_ports().is_empty());
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(std::net::TcpListener::bind(("127.0.0.1", port)).is_ok());
    }

    #[tokio::test]
    async fn port_in_use_is_skipped_and_retried() {
        let holder = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = holder.local_addr().unwrap().port();
        let mut fwd = PortForwarder::new(fixed(Ipv4Addr::new(127, 0, 0, 2)));
        fwd.reconcile(&set(&[port])).await;
        assert!(fwd.open_ports().is_empty(), "이미 쓰는 포트는 열지 않는다");
        drop(holder);
        fwd.reconcile(&set(&[port])).await;
        assert_eq!(fwd.open_ports(), set(&[port]), "비면 다음에 연다");
    }

    #[tokio::test]
    async fn reresolves_ip_when_first_connect_fails() {
        let port = free_port();
        fake_distro(port).await;
        let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let c2 = calls.clone();
        // 처음에는 아무도 없는 주소(127.0.0.3)를 주고, 다시 물으면 맞는 주소를 준다.
        let resolver: Resolver = Arc::new(move || {
            let n = c2.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Box::pin(async move { Some(if n == 0 { Ipv4Addr::new(127, 0, 0, 3) } else { Ipv4Addr::new(127, 0, 0, 2) }) })
        });
        let mut fwd = PortForwarder::new(resolver);
        fwd.reconcile(&set(&[port])).await;
        let mut c = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        c.write_all(b"ok").await.unwrap();
        c.shutdown().await.unwrap();
        let mut got = String::new();
        c.read_to_string(&mut got).await.unwrap();
        assert_eq!(got, "OK끝");
        assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 2);
    }
}
