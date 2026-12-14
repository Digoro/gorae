//! Windows 127.0.0.1:<port> ??諛고룷????dockerd ?좊땳???뚯폆 以묎퀎.
//!
//! WSL??localhost ?ъ썙??wslrelay)? TCP half-close瑜?吏?먰븯吏 ?딆븘 `docker run`/`exec` 異쒕젰???щ씪吏꾨떎.
//! (docs/rootfs.md 李멸퀬) 洹몃옒??Gorae媛 Windows 履??ы듃瑜?吏곸젒 ?닿퀬, ?곌껐留덈떎
//! `wsl.exe --exec socat - UNIX-CONNECT:/var/run/docker.sock`???쒖??낆텧?μ쑝濡??뉖뒗??
//! ?대씪?댁뼵?멸? ?≪떊???レ쑝硫?socat??stdin留??リ퀬, ?붿쭊 ?묐떟? ?앷퉴吏 ?꾨떖?쒕떎.
//!
//! wsl.exe ?ㅽ뻾???곌껐??~100ms媛 嫄몃━誘濡? 誘몃━ ?꾩썙 ???곌껐 ????대떎.
//! ?? ?곌껐??爰쇰궡 ???뚮쭔 ?ㅼ떆 梨꾩슦怨??좏쑕 ???꾨줈?몄뒪瑜??덈줈 ?꾩슦吏 ?딆쓬),
//! ?ㅻ옒???곌껐? dockerd媛 ?リ린 ?꾩뿉 踰꾨┛??

use std::collections::VecDeque;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tokio::io::AsyncWriteExt;
use tokio::net::{TcpListener, TcpStream};
use tokio::process::Child;
use tokio::task::JoinSet;

use super::error::{EngineError, ErrorKind};
use super::wsl;

/// 諛고룷????以묎퀎湲?tools/gorae-relay). ?몄옄 ?놁씠 /var/run/docker.sock???곌껐?쒕떎.
/// socat ????곕뒗 ?댁쑀: wsl.exe???꾨줈?몄뒪媛 ?앸굹??stdout EOF瑜??꾨떖?섎뒗?? socat? ?붿쭊??癒쇱? ?レ븘??/// stdin???대젮 ?덉쑝硫??앸굹吏 ?딆븘 `docker run -i`媛 硫덉텣?? gorae-relay???붿쭊???レ쑝硫?諛붾줈 ?앸궃?? (docs/rootfs.md)
const RELAY_PROGRAM: &str = "/usr/local/bin/gorae-relay";

#[derive(Debug, Clone, Copy)]
pub struct PoolOptions {
    /// 誘몃━ ?꾩썙 ???곌껐 ??
    pub size: usize,
    /// ? ?곌껐??理쒕? ?좏쑕 ?쒓컙. dockerd媛 ?붿껌 ?녿뒗 ?곌껐???リ린 ?꾩뿉 踰꾨젮???쒕떎.
    pub max_idle: Duration,
}

impl Default for PoolOptions {
    fn default() -> Self {
        Self { size: 2, max_idle: Duration::from_secs(60) }
    }
}

/// ?ㅽ뻾 以묒씤 以묎퀎. drop?섍굅??`stop()`?섎㈃ 由ъ뒪?덉? 紐⑤뱺 ?곌껐???ル뒗??
pub struct Relay {
    port: u16,
    pool: Arc<Pool>,
    accept_task: tokio::task::JoinHandle<()>,
}

impl Relay {
    /// 127.0.0.1:<port>??由ъ뒯???쒖옉?쒕떎. ?? 爰쇱쭊 ?곹깭濡??쒖옉?쒕떎(?붿쭊??????`enable_pool`).
    pub async fn start(port: u16, pool_options: PoolOptions) -> Result<Self, EngineError> {
        let listener = TcpListener::bind(("127.0.0.1", port)).await.map_err(|e| bind_error(port, &e))?;
        let pool = Arc::new(Pool::new(pool_options));
        let accept_pool = pool.clone();
        let accept_task = tokio::spawn(async move { accept_loop(listener, accept_pool).await });
        tracing::info!(port, "以묎퀎 ?쒖옉");
        Ok(Self { port, pool, accept_task })
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    /// ?붿쭊???묐떟?섍린 ?쒖옉???????耳좊떎. (?붿쭊???④린 ?꾩뿉 誘몃━ ?꾩슫 ?곌껐? 諛붾줈 ?ㅽ뙣?섎?濡?
    pub fn enable_pool(&self) {
        self.pool.enabled.store(true, Ordering::SeqCst);
        Pool::refill(&self.pool);
    }

    /// ????湲?以묒씤 ?곌껐 ??吏꾨떒/?뚯뒪?몄슜).
    pub fn pooled(&self) -> usize {
        self.pool.entries.lock().unwrap().len()
    }

    pub fn stop(self) {
        drop(self);
    }
}

impl Drop for Relay {
    fn drop(&mut self) {
        // accept 猷⑦봽瑜?硫덉텛硫?洹??덉쓽 JoinSet??drop?섏뼱 吏꾪뻾 以묒씤 ?곌껐 ?묒뾽??紐⑤몢 以묐떒?쒕떎.
        // ?먯떇 ?꾨줈?몄뒪??kill_on_drop?쇰줈 ?뺣━?쒕떎.
        self.accept_task.abort();
        self.pool.close();
        tracing::info!(port = self.port, "以묎퀎 以묒?");
    }
}

fn bind_error(port: u16, e: &std::io::Error) -> EngineError {
    match e.kind() {
        std::io::ErrorKind::AddrInUse => EngineError::new(ErrorKind::PortInUse(port), e.to_string()),
        // WSAEACCES(10013): Hyper-V ?깆씠 ?덉빟???ы듃 踰붿쐞
        std::io::ErrorKind::PermissionDenied => EngineError::new(ErrorKind::PortReserved(port), e.to_string()),
        _ => EngineError::new(ErrorKind::Other, format!("127.0.0.1:{port} 由ъ뒯 ?ㅽ뙣: {e}")),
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
                            tracing::debug!(id, error = %e, "以묎퀎 ?곌껐 ?ㅻ쪟");
                        }
                    });
                }
                Err(e) => {
                    // ?쇱떆???ㅻ쪟(由ъ냼??遺議??????좉퉸 ?ш퀬 怨꾩냽?쒕떎.
                    tracing::warn!(error = %e, "accept ?ㅽ뙣");
                    tokio::time::sleep(Duration::from_millis(100)).await;
                }
            },
            // ?앸궃 ?곌껐 ?묒뾽??嫄곕뫊??JoinSet??而ㅼ?吏 ?딄쾶 ?쒕떎.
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

    // ?대씪?댁뼵?????붿쭊. ?대씪?댁뼵?멸? ?≪떊???レ쑝硫?EOF) ?먯떇 stdin留??ル뒗??half-close 蹂댁〈).
    let up = async move {
        let r = tokio::io::copy(&mut rd, &mut cin).await;
        let _ = cin.shutdown().await;
        drop(cin);
        r
    };
    // ?붿쭊 ???대씪?댁뼵?? ?붿쭊 履쎌씠 ?앸굹硫??대씪?댁뼵?몃줈 FIN??蹂대궦??
    let down = async move {
        let r = tokio::io::copy(&mut cout, &mut wr).await;
        let _ = wr.shutdown().await;
        r
    };
    let (u, d) = tokio::join!(up, down);
    // ?묒そ???앸굹硫??먯떇? 怨?醫낅즺?쒕떎. ?⑥븘 ?덉쑝硫??뺣━?쒕떎.
    if tokio::time::timeout(Duration::from_secs(2), child.wait()).await.is_err() {
        let _ = child.kill().await;
    }
    tracing::trace!(id, pooled, up = ?u.as_ref().ok(), down = ?d.as_ref().ok(), ms = t0.elapsed().as_millis() as u64, "以묎퀎 ?곌껐 醫낅즺");
    Ok(())
}

/// 以묎퀎???먯떇 ?꾨줈?몄뒪: `wsl.exe -d gorae -u root --exec /usr/local/bin/gorae-relay`
fn spawn_relay() -> std::io::Result<Child> {
    wsl::command(wsl::exec_args(RELAY_PROGRAM, std::iter::empty::<&str>()))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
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

    /// ?????덈뒗 ?곌껐 ?섎굹瑜?爰쇰궦?? ????놁쑝硫??덈줈 ?꾩슫?? 諛섑솚媛믪쓽 bool? ??먯꽌 爰쇰깉?붿?.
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
                // ?ㅻ옒?먭굅???대? ?앸궃 ?곌껐? 踰꾨┛??drop ??kill).
            }
            found
        };
        Pool::refill(pool);
        match found {
            Some(child) => Ok((child, true)),
            None => Ok((spawn_relay()?, false)),
        }
    }

    /// ???紐⑺몴 ?ш린源뚯? 梨꾩슫?? ?대? 梨꾩슦??以묒씠硫??꾨Т寃껊룄 ?섏? ?딅뒗??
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
                        tracing::warn!(error = %e, "? ?곌껐 ?앹꽦 ?ㅽ뙣");
                        break;
                    }
                }
            }
            pool.refilling.store(false, Ordering::SeqCst);
        });
    }

    /// max_idle ?ㅼ뿉 ???곌껐???꾩쭅 ????덉쑝硫?踰꾨┛?? ?ㅼ떆 梨꾩슦吏???딅뒗???좏쑕 ???꾨줈?몄뒪 ?앹꽦 ?놁쓬).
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
        // 鍮??ы듃瑜??살뼱??以묎퀎瑜??닿퀬 ?ル뒗?? ?ㅼ젣 wsl.exe???곌껐???ㅼ뼱????ㅽ뻾?섎?濡??ш린?쒕뒗 ?꾩슦吏 ?딅뒗??
        let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let relay = Relay::start(port, PoolOptions::default()).await.unwrap();
        assert_eq!(relay.pooled(), 0);
        relay.stop();
        // 由ъ뒪?덇? ?ロ삍?쇰?濡?媛숈? ?ы듃瑜??ㅼ떆 ?????덉뼱???쒕떎.
        tokio::time::sleep(Duration::from_millis(50)).await;
        let again = std::net::TcpListener::bind(("127.0.0.1", port));
        assert!(again.is_ok());
    }
}
