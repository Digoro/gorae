//! Docker 엔진 관리: WSL 점검, 배포판 import, dockerd 시작/중지, 중계, 헬스체크.
//!
//! 구조 (docs/rootfs.md 참고)
//!   docker.exe ─TCP─▶ Relay(127.0.0.1:port) ─wsl.exe stdio─▶ socat ─▶ /var/run/docker.sock ─▶ dockerd
//!
//! 상태는 `watch` 채널로 내보낸다. UI/트레이는 `subscribe()`로 받아서 그린다.
//! 시작·중지·이동·정리는 내부 잠금으로 직렬화한다.

pub mod daemon;
pub mod decode;
pub mod error;
pub mod network;
pub mod pathfix;
pub mod ping;
pub mod portfwd;
pub mod relay;
pub mod wsl;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use tokio::sync::{Mutex, watch};

pub use error::{EngineError, ErrorKind};

use daemon::Daemon;
use relay::{PoolOptions, Relay};

/// 시작 단계. UI에 진행 상황으로 보여 준다.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartPhase {
    CheckingWsl,
    /// 첫 실행: 배포판을 만드는 중
    Importing,
    StartingDaemon,
    WaitingForEngine,
}

impl StartPhase {
    pub fn label(self) -> &'static str {
        match self {
            StartPhase::CheckingWsl => "WSL 확인 중",
            StartPhase::Importing => "엔진 설치 중 (처음 한 번)",
            StartPhase::StartingDaemon => "Docker 엔진 시작 중",
            StartPhase::WaitingForEngine => "Docker 엔진 응답 대기 중",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EngineState {
    Stopped,
    Starting(StartPhase),
    Running,
    Stopping,
    /// 데이터 이동, 디스크 정리 같은 관리 작업 중
    Maintenance(&'static str),
    Error(EngineError),
}

impl EngineState {
    pub fn is_running(&self) -> bool {
        matches!(self, EngineState::Running)
    }
}

#[derive(Debug, Clone)]
pub struct EngineConfig {
    pub port: u16,
    pub data_dir: PathBuf,
    pub rootfs: PathBuf,
    pub log_dir: PathBuf,
    /// dockerd가 `/_ping`에 응답할 때까지 기다리는 시간
    pub start_timeout: Duration,
    pub pool: PoolOptions,
    /// 프록시와 사내 CA. dockerd를 시작할 때 적용한다.
    pub network: network::Network,
}

impl EngineConfig {
    pub fn from_config(cfg: &crate::config::Config) -> Self {
        Self {
            port: cfg.engine_port,
            data_dir: cfg.data_dir(),
            rootfs: crate::config::paths::rootfs(),
            log_dir: crate::config::paths::log_dir(),
            // 보안 프로그램이 많은 PC에서는 WSL VM과 dockerd가 느리게 뜰 수 있어 넉넉히 둔다(응답이 오면 바로 끝난다).
            start_timeout: Duration::from_secs(180),
            pool: PoolOptions::default(),
            network: network::Network {
                http_proxy: cfg.http_proxy.clone(),
                https_proxy: cfg.https_proxy.clone(),
                no_proxy: cfg.no_proxy.clone(),
                ca_cert: cfg.ca_cert.clone(),
            },
        }
    }
}

struct Running {
    daemon: Arc<Daemon>,
    relay: Relay,
}

pub struct Engine {
    config: std::sync::Mutex<EngineConfig>,
    state_tx: watch::Sender<EngineState>,
    /// 시작/중지/관리 작업 직렬화
    op: Mutex<Option<Running>>,
    /// 의도한 중지인지(감시 작업이 오류로 오인하지 않도록)
    stopping: Arc<AtomicBool>,
}

impl Engine {
    pub fn new(config: EngineConfig) -> Arc<Self> {
        let (state_tx, _) = watch::channel(EngineState::Stopped);
        Arc::new(Self {
            config: std::sync::Mutex::new(config),
            state_tx,
            op: Mutex::new(None),
            stopping: Arc::new(AtomicBool::new(false)),
        })
    }

    pub fn subscribe(&self) -> watch::Receiver<EngineState> {
        self.state_tx.subscribe()
    }

    pub fn state(&self) -> EngineState {
        self.state_tx.borrow().clone()
    }

    pub fn config(&self) -> EngineConfig {
        self.config.lock().unwrap().clone()
    }

    /// 엔진 데이터의 실제 위치. 배포판이 등록되어 있으면 WSL 등록 정보의 경로,
    /// 아니면 설정값(다음 import 위치).
    pub fn data_dir(&self) -> PathBuf {
        wsl::registered_base_path().unwrap_or_else(|| self.config().data_dir)
    }

    /// 엔진 데이터 VHD 크기(바이트). 배포판이 없으면 None.
    pub fn data_size(&self) -> Option<u64> {
        std::fs::metadata(self.data_dir().join("ext4.vhdx")).ok().map(|m| m.len())
    }

    /// 엔진 포트 변경. 실행 중이면 다음 시작부터 적용된다.
    pub fn set_port(&self, port: u16) {
        self.config.lock().unwrap().port = port;
    }

    /// 프록시·CA 변경. 다음 시작부터 적용된다.
    pub fn set_network(&self, network: network::Network) {
        self.config.lock().unwrap().network = network;
    }

    /// 배포판(WSL VM)의 메모리 사용량(바이트). `/proc/meminfo`의 전체 − 사용 가능. 실행 중이 아니면 None.
    pub async fn memory_used(&self) -> Option<u64> {
        if !self.state().is_running() {
            return None;
        }
        let out = wsl::exec("/bin/cat", ["/proc/meminfo"]).await.ok()?;
        if !out.success() {
            return None;
        }
        parse_meminfo_used(&out.stdout)
    }

    fn set_state(&self, s: EngineState) {
        tracing::info!(state = ?s, "엔진 상태");
        self.state_tx.send_replace(s);
    }

    /// 엔진을 시작한다. 이미 실행 중이면 바로 성공한다.
    pub async fn start(self: &Arc<Self>) -> Result<(), EngineError> {
        let mut op = self.op.lock().await;
        if op.is_some() && self.state().is_running() {
            return Ok(());
        }
        // 이전 실행의 잔여물(오류로 끝난 경우 등)을 정리한다.
        if let Some(prev) = op.take() {
            prev.daemon.kill().await;
        }
        self.stopping.store(false, Ordering::SeqCst);
        let cfg = self.config();
        match self.start_inner(&cfg).await {
            Ok(running) => {
                running.relay.enable_pool();
                self.spawn_monitor(running.daemon.clone());
                *op = Some(running);
                self.set_state(EngineState::Running);
                Ok(())
            }
            Err(e) => {
                tracing::error!(error = %e, "엔진 시작 실패");
                self.set_state(EngineState::Error(e.clone()));
                Err(e)
            }
        }
    }

    async fn start_inner(&self, cfg: &EngineConfig) -> Result<Running, EngineError> {
        self.set_state(EngineState::Starting(StartPhase::CheckingWsl));
        wsl::check_available().await?;

        if !wsl::distro_exists().await? {
            self.set_state(EngineState::Starting(StartPhase::Importing));
            let t = Instant::now();
            wsl::import(&cfg.data_dir, &cfg.rootfs).await?;
            tracing::info!(ms = t.elapsed().as_millis() as u64, dir = %cfg.data_dir.display(), "배포판 import 완료");
        }

        // 포트를 먼저 연다. 충돌이면 dockerd를 띄우기 전에 알린다.
        let relay = Relay::start(cfg.port, cfg.pool).await?;

        self.set_state(EngineState::Starting(StartPhase::StartingDaemon));
        // 이전 Gorae가 비정상 종료해 dockerd가 남아 있으면 정리한다(남은 프로세스는 ~10초 안에 사라지지만 기다리지 않는다).
        stop_dockerd_in_distro().await;
        network::apply_ca(cfg.network.ca_cert.as_deref()).await?;
        let daemon = Arc::new(Daemon::spawn(&cfg.log_dir, &cfg.network.env_args())?);

        self.set_state(EngineState::Starting(StartPhase::WaitingForEngine));
        let deadline = Instant::now() + cfg.start_timeout;
        let mut exit_rx = daemon.exit_receiver();
        let started = Instant::now();
        let mut attempt = 0u32;
        let mut last_reason = String::new();
        loop {
            if let Some(exit) = exit_rx.borrow().clone() {
                return Err(exit.to_error());
            }
            // 시도당 제한은 넉넉히 둔다: 보안 프로그램이 있는 PC에서는 wsl.exe 한 번 실행에 3~7초가 걸려,
            // 3초로 끊으면 매번 처음부터 다시 시작해 영영 성공하지 못한다(실측).
            attempt += 1;
            match ping::ping_diag(cfg.port, Duration::from_secs(30)).await {
                Ok(()) => return Ok(Running { daemon, relay }),
                Err(reason) => {
                    // 같은 이유가 계속되면 20번에 한 번만 남긴다.
                    if reason != last_reason || attempt % 20 == 0 {
                        tracing::info!(attempt, elapsed_s = started.elapsed().as_secs(), %reason, "엔진 응답 확인 실패");
                    }
                    last_reason = reason;
                }
            }
            if Instant::now() >= deadline {
                daemon.kill().await;
                let _ = wsl::terminate().await;
                // 원인을 알 수 있게 dockerd 로그 끝부분을 같이 남긴다(없으면 생략).
                let tail = std::fs::read(cfg.log_dir.join("dockerd.log"))
                    .map(|b| String::from_utf8_lossy(&b[b.len().saturating_sub(1500)..]).trim().to_string())
                    .unwrap_or_default();
                let mut detail = format!("{}초 동안 /_ping 응답 없음", cfg.start_timeout.as_secs());
                if !last_reason.is_empty() {
                    detail.push_str(&format!("\n마지막 확인 결과({}번째 시도): {}", attempt, last_reason));
                }
                if !tail.is_empty() {
                    detail.push_str("\ndockerd 로그 끝:\n");
                    detail.push_str(&tail);
                }
                return Err(EngineError::new(ErrorKind::StartTimeout, detail));
            }
            // dockerd 종료나 다음 재시도 중 먼저 오는 것을 기다린다.
            let _ = tokio::time::timeout(Duration::from_millis(250), exit_rx.changed()).await;
        }
    }

    /// dockerd가 예기치 않게 끝나면 Error 상태로 바꾸고 중계를 닫는다.
    fn spawn_monitor(self: &Arc<Self>, daemon: Arc<Daemon>) {
        let engine = Arc::downgrade(self);
        let stopping = self.stopping.clone();
        let mut rx = daemon.exit_receiver();
        tokio::spawn(async move {
            let _ = rx.wait_for(|e| e.is_some()).await;
            if stopping.load(Ordering::SeqCst) {
                return;
            }
            let Some(engine) = engine.upgrade() else { return };
            let exit = rx.borrow().clone();
            let err = exit.map(|e| e.to_error()).unwrap_or_else(|| EngineError::new(ErrorKind::DockerdExited, ""));
            tracing::error!(error = %err, "dockerd가 예기치 않게 종료됨");
            let mut op = engine.op.lock().await;
            // 같은 dockerd에 대한 감시인지 확인하고 정리한다.
            if op.as_ref().is_some_and(|r| Arc::ptr_eq(&r.daemon, &daemon)) {
                *op = None;
                engine.set_state(EngineState::Error(err));
            }
        });
    }

    /// 엔진을 중지한다: dockerd 정상 종료(컨테이너 정지) → `wsl -t gorae` → 중계 닫기.
    pub async fn stop(&self) -> Result<(), EngineError> {
        let mut op = self.op.lock().await;
        self.stop_locked(&mut op).await
    }

    async fn stop_locked(&self, op: &mut Option<Running>) -> Result<(), EngineError> {
        self.stopping.store(true, Ordering::SeqCst);
        self.set_state(EngineState::Stopping);
        let running = op.take();
        if running.is_some() {
            stop_dockerd_in_distro().await;
        }
        let result = wsl::terminate().await;
        if let Some(r) = running {
            r.daemon.kill().await;
            drop(r.relay);
        }
        match &result {
            Ok(()) => self.set_state(EngineState::Stopped),
            Err(e) => self.set_state(EngineState::Error(e.clone())),
        }
        result
    }

    /// 엔진 데이터(배포판 VHD)를 다른 폴더로 옮긴다. 엔진이 실행 중이면 거부한다.
    /// 성공하면 새 경로를 돌려준다. 설정 파일 저장은 호출자가 한다.
    pub async fn move_data(&self, new_dir: &Path) -> Result<PathBuf, EngineError> {
        let mut op = self.op.lock().await;
        if op.is_some() {
            return Err(EngineError::new(ErrorKind::EngineBusy, ""));
        }
        if wsl::registered_base_path().is_none() {
            // 배포판이 아직 없으면 옮길 것이 없다. 설정만 바꾸면 다음 import가 새 위치에 만든다.
            validate_new_data_dir(&self.config().data_dir, new_dir, 0, None)?;
            self.config.lock().unwrap().data_dir = new_dir.to_path_buf();
            return Ok(new_dir.to_path_buf());
        }
        let cur = self.data_dir();
        let vhd_size = self.data_size().unwrap_or(0);
        validate_new_data_dir(&cur, new_dir, vhd_size, free_space(new_dir))?;
        self.set_state(EngineState::Maintenance("엔진 데이터 이동 중"));
        let result = async {
            wsl::terminate().await?;
            wsl::wait_vhd_released(&cur.join("ext4.vhdx"), Duration::from_secs(120)).await?;
            wsl::move_distro(new_dir).await
        }
        .await;
        match result {
            Ok(()) => {
                self.config.lock().unwrap().data_dir = new_dir.to_path_buf();
                self.set_state(EngineState::Stopped);
                *op = None;
                Ok(new_dir.to_path_buf())
            }
            Err(e) => {
                self.set_state(EngineState::Error(e.clone()));
                Err(e)
            }
        }
    }

    /// 배포판 초기화: 중지 → `wsl --unregister`(이미지·컨테이너·볼륨 전부 삭제) → 새로 import해서 시작.
    pub async fn reset(self: &Arc<Self>) -> Result<(), EngineError> {
        {
            let mut op = self.op.lock().await;
            if op.is_some() {
                self.stop_locked(&mut op).await?;
            } else {
                wsl::terminate().await?;
            }
            self.set_state(EngineState::Maintenance("배포판 초기화 중"));
            if let Err(e) = wsl::unregister().await {
                self.set_state(EngineState::Error(e.clone()));
                return Err(e);
            }
            tracing::warn!("배포판을 초기화했습니다");
            self.set_state(EngineState::Stopped);
        }
        self.start().await
    }

    /// 디스크 정리: 지운 이미지의 공간을 VHD에서 돌려받는다.
    /// 실행 중이면 fstrim → 중지 → `wsl --manage gorae --compact` → 다시 시작.
    /// (스파스 VHD는 실측상 공간을 돌려주지 않고 compact를 막으므로 쓰지 않는다. docs/rootfs.md)
    pub async fn clean_disk(self: &Arc<Self>) -> Result<(u64, u64), EngineError> {
        let was_running;
        {
            let mut op = self.op.lock().await;
            was_running = op.is_some();
            if was_running {
                let _ = wsl::exec("/sbin/fstrim", ["/"]).await;
                self.stop_locked(&mut op).await?;
            } else {
                wsl::terminate().await?;
            }
            let vhd = self.data_dir().join("ext4.vhdx");
            let before = std::fs::metadata(&vhd).map(|m| m.len()).unwrap_or(0);
            self.set_state(EngineState::Maintenance("디스크 정리 중"));
            if let Err(e) = wsl::compact().await {
                self.set_state(EngineState::Error(e.clone()));
                return Err(e);
            }
            let after = std::fs::metadata(&vhd).map(|m| m.len()).unwrap_or(0);
            self.set_state(EngineState::Stopped);
            tracing::info!(before, after, "디스크 정리 완료");
            if !was_running {
                return Ok((before, after));
            }
            drop(op);
            let r = self.start().await;
            r.map(|_| (before, after))
        }
    }
}

/// 배포판 안의 dockerd를 정상 종료시키고 끝날 때까지(최대 20초) 기다린다. 없으면 바로 끝난다.
/// SIGTERM을 받은 dockerd는 실행 중인 컨테이너를 정지시킨 뒤 끝난다.
async fn stop_dockerd_in_distro() {
    const SCRIPT: &str = "pgrep -x dockerd >/dev/null || exit 0; pkill -TERM -x dockerd; \
        i=0; while [ $i -lt 80 ]; do pgrep -x dockerd >/dev/null || exit 0; sleep 0.25; i=$((i+1)); done; \
        pkill -KILL -x dockerd; exit 0";
    match wsl::exec("/bin/sh", ["-c", SCRIPT]).await {
        Ok(o) if !o.success() => tracing::warn!(msg = %o.message(), "dockerd 정리 실패"),
        Err(e) => tracing::warn!(error = %e, "dockerd 정리 실패"),
        _ => {}
    }
}

/// `/proc/meminfo`에서 `MemTotal - MemAvailable`(바이트)을 계산한다.
pub fn parse_meminfo_used(text: &str) -> Option<u64> {
    let kb = |key: &str| -> Option<u64> {
        text.lines().find_map(|l| l.strip_prefix(key)?.trim().trim_end_matches("kB").trim().parse().ok())
    };
    let total = kb("MemTotal:")?;
    let avail = kb("MemAvailable:")?;
    Some(total.saturating_sub(avail) * 1024)
}

/// 데이터 이동 대상 폴더 검증. (순수 함수: 단위 테스트 대상)
pub fn validate_new_data_dir(current: &Path, new_dir: &Path, vhd_size: u64, free: Option<u64>) -> Result<(), EngineError> {
    let invalid = |msg: String| Err(EngineError::new(ErrorKind::InvalidDataDir, msg));
    if !new_dir.is_absolute() {
        return invalid(format!("절대 경로가 아닙니다: {}", new_dir.display()));
    }
    let norm = |p: &Path| p.to_string_lossy().trim_end_matches(['\\', '/']).to_lowercase();
    if norm(current) == norm(new_dir) {
        return invalid("지금 쓰고 있는 폴더와 같습니다".into());
    }
    if new_dir.starts_with(current) {
        return invalid("지금 데이터 폴더 안쪽으로는 옮길 수 없습니다".into());
    }
    if new_dir.exists() {
        let empty = std::fs::read_dir(new_dir).map(|mut d| d.next().is_none()).unwrap_or(false);
        if !empty {
            return invalid(format!("비어 있지 않은 폴더입니다: {}", new_dir.display()));
        }
    }
    if let Some(free) = free {
        // 이동 중 임시 공간 여유를 위해 10%를 더 요구한다.
        let need = vhd_size + vhd_size / 10;
        if free < need {
            return invalid(format!(
                "공간이 부족합니다: 필요 {} MB, 남은 공간 {} MB",
                need / (1024 * 1024),
                free / (1024 * 1024)
            ));
        }
    }
    Ok(())
}

/// 경로가 속한 드라이브의 사용 가능 공간. 경로가 아직 없으면 가장 가까운 상위 폴더 기준.
pub fn free_space(path: &Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    let mut p = path;
    while !p.exists() {
        p = p.parent()?;
    }
    let wide: Vec<u16> = p.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
    let mut free: u64 = 0;
    // SAFETY: wide는 NUL로 끝나는 유효한 UTF-16 경로이고, 출력 포인터는 지역 변수를 가리킨다.
    let ok = unsafe {
        windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(wide.as_ptr(), &mut free, std::ptr::null_mut(), std::ptr::null_mut())
    };
    (ok != 0).then_some(free)
}

#[cfg(test)]
mod tests {
    use super::*;

    const GB: u64 = 1024 * 1024 * 1024;

    #[test]
    fn rejects_same_or_nested_dir() {
        let cur = Path::new(r"C:\Users\a\AppData\Local\gorae\wsl");
        assert!(validate_new_data_dir(cur, Path::new(r"c:\users\a\appdata\local\gorae\wsl\"), GB, None).is_err());
        assert!(validate_new_data_dir(cur, Path::new(r"C:\Users\a\AppData\Local\gorae\wsl\sub"), GB, None).is_err());
    }

    #[test]
    fn rejects_relative_path() {
        assert!(validate_new_data_dir(Path::new(r"C:\a"), Path::new(r"gorae\wsl"), GB, None).is_err());
    }

    #[test]
    fn rejects_non_empty_dir() {
        let dir = std::env::temp_dir().join(format!("gorae-move-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("x"), "x").unwrap();
        let e = validate_new_data_dir(Path::new(r"C:\nowhere"), &dir, GB, None).unwrap_err();
        assert_eq!(e.kind, ErrorKind::InvalidDataDir);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn checks_free_space() {
        let new = Path::new(r"Z:\gorae-nonexistent\wsl");
        assert!(validate_new_data_dir(Path::new(r"C:\a"), new, 10 * GB, Some(10 * GB)).is_err());
        assert!(validate_new_data_dir(Path::new(r"C:\a"), new, 10 * GB, Some(12 * GB)).is_ok());
    }

    #[test]
    fn meminfo_used() {
        let t = "MemTotal:        8101536 kB\nMemFree:         7000000 kB\nMemAvailable:    7678272 kB\n";
        assert_eq!(parse_meminfo_used(t), Some((8101536 - 7678272) * 1024));
        assert_eq!(parse_meminfo_used("MemTotal: 1 kB\n"), None);
    }

    #[test]
    fn free_space_of_temp_dir() {
        let f = free_space(&std::env::temp_dir().join("gorae-not-created-yet").join("x"));
        assert!(f.is_some_and(|v| v > 0));
    }
}
