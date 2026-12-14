//! Tauri 연결층: 화면(React)이 부르는 명령과, 화면으로 보내는 이벤트.
//!
//! - 엔진 상태가 바뀌면 `engine-state` 이벤트
//! - 컨테이너·이미지가 바뀌면 `docker-changed` 이벤트(화면이 목록을 다시 읽는다)
//! - 로그·사용량은 화면이 연 채널로 스트리밍한다(`logs_open`/`stats_open`, 닫으면 중단)

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use futures_util::StreamExt;
use serde::Serialize;
use tauri::ipc::Channel;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::config::{self, Config};
use crate::docker::client::{DockerApi, EngineVersion};
use crate::docker::model::{format_size, ContainerDetail, ContainerRow, ImageRow, LogLine, StatsView};
use crate::docker::watch::ChangeFeed;
use crate::engine::{Engine, EngineConfig, EngineState};

pub struct AppState {
    engine: Arc<Engine>,
    feed: ChangeFeed,
    config: Mutex<Config>,
    streams: Mutex<HashMap<u64, tauri::async_runtime::JoinHandle<()>>>,
    next_stream: AtomicU64,
    exiting: AtomicBool,
}

// ---------------------------------------------------------------------------
// 화면으로 보내는 값

#[derive(Debug, Clone, Serialize)]
pub struct ErrorDto {
    pub title: String,
    pub hint: String,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct EngineDto {
    /// `stopped` | `starting` | `running` | `stopping` | `maintenance` | `error`
    pub kind: &'static str,
    /// 시작 단계·관리 작업 같은 진행 문구. 없으면 빈 문자열
    pub progress: String,
    pub error: Option<ErrorDto>,
    pub port: u16,
}

pub fn engine_dto(state: &EngineState, port: u16) -> EngineDto {
    let (kind, progress, error) = match state {
        EngineState::Stopped => ("stopped", String::new(), None),
        EngineState::Starting(p) => ("starting", p.label().to_string(), None),
        EngineState::Running => ("running", String::new(), None),
        EngineState::Stopping => ("stopping", "엔진을 멈추는 중입니다".to_string(), None),
        EngineState::Maintenance(m) => ("maintenance", (*m).to_string(), None),
        EngineState::Error(e) => ("error", String::new(), Some(ErrorDto { title: e.title(), hint: e.hint(), detail: e.detail.clone() })),
    };
    EngineDto { kind, progress, error, port }
}

#[derive(Debug, Clone, Serialize)]
pub struct Overview {
    pub engine_version: String,
    /// 배포판 메모리 사용량(바이트). 모르면 None
    pub memory_bytes: Option<u64>,
    pub app_version: &'static str,
    pub log_dir: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ImageList {
    pub rows: Vec<ImageRow>,
    pub total_size: u64,
    pub total_label: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Settings {
    pub theme: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct LogEvent {
    pub lines: Vec<LogLine>,
    /// 스트림이 끝남(컨테이너가 멈췄거나 연결이 끊김)
    pub ended: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct StatsEvent {
    pub stats: Option<StatsView>,
    pub ended: bool,
    pub error: Option<String>,
}

// ---------------------------------------------------------------------------
// 시작

pub fn setup(app: &AppHandle) -> Result<(), Box<dyn std::error::Error>> {
    let cfg = Config::load(&config::paths::config_file()).unwrap_or_else(|e| {
        tracing::error!(error = %e, "설정 파일을 읽지 못해 기본값을 씁니다");
        Config::default()
    });
    let engine_cfg = EngineConfig::from_config(&cfg);
    // Engine과 ChangeFeed는 tokio 런타임 안에서 만들어야 한다.
    let state = tauri::async_runtime::block_on(async move {
        let engine = Engine::new(engine_cfg);
        let feed = ChangeFeed::spawn(engine.clone());
        AppState {
            engine,
            feed,
            config: Mutex::new(cfg),
            streams: Mutex::new(HashMap::new()),
            next_stream: AtomicU64::new(1),
            exiting: AtomicBool::new(false),
        }
    });
    let engine = state.engine.clone();
    let mut changes = state.feed.subscribe();
    app.manage(state);

    // 엔진 상태 → 화면
    let h = app.clone();
    let e = engine.clone();
    let mut rx = engine.subscribe();
    tauri::async_runtime::spawn(async move {
        loop {
            let dto = engine_dto(&rx.borrow_and_update(), e.config().port);
            let _ = h.emit("engine-state", dto);
            if rx.changed().await.is_err() {
                break;
            }
        }
    });

    // 컨테이너·이미지 변경 → 화면
    let h = app.clone();
    tauri::async_runtime::spawn(async move {
        while changes.changed().await.is_ok() {
            let _ = h.emit("docker-changed", ());
        }
    });

    // 앱을 열면 엔진을 바로 시작한다(실패는 상태로 화면에 나온다).
    tauri::async_runtime::spawn(async move {
        let _ = engine.start().await;
    });
    Ok(())
}

/// 앱을 끝내기 전에 엔진을 정상 종료한다(컨테이너 정지, dockerd 종료). 두 번째 호출은 무시한다.
pub fn on_exit_requested(app: &AppHandle, api: &tauri::ExitRequestApi) {
    let Some(state) = app.try_state::<AppState>() else { return };
    if state.exiting.swap(true, Ordering::SeqCst) {
        return; // 이미 종료 중
    }
    let cur = state.engine.state();
    if matches!(cur, EngineState::Stopped | EngineState::Error(_)) {
        return; // 멈출 것이 없다
    }
    api.prevent_exit();
    let engine = state.engine.clone();
    let h = app.clone();
    tauri::async_runtime::spawn(async move {
        let _ = engine.stop().await;
        h.exit(0);
    });
}

// ---------------------------------------------------------------------------
// 명령

fn api(state: &AppState) -> Result<DockerApi, String> {
    if !state.engine.state().is_running() {
        return Err("엔진이 실행 중이 아닙니다".into());
    }
    DockerApi::connect(state.engine.config().port).map_err(|e| e.message)
}

fn stream_api(state: &AppState) -> Result<DockerApi, String> {
    if !state.engine.state().is_running() {
        return Err("엔진이 실행 중이 아닙니다".into());
    }
    DockerApi::connect_for_streams(state.engine.config().port).map_err(|e| e.message)
}

#[tauri::command]
pub fn get_engine(state: State<'_, AppState>) -> EngineDto {
    engine_dto(&state.engine.state(), state.engine.config().port)
}

#[tauri::command]
pub async fn engine_start(state: State<'_, AppState>) -> Result<(), String> {
    state.engine.start().await.map_err(|e| e.title())
}

#[tauri::command]
pub async fn engine_stop(state: State<'_, AppState>) -> Result<(), String> {
    state.engine.stop().await.map_err(|e| e.title())
}

#[tauri::command]
pub async fn get_overview(state: State<'_, AppState>) -> Result<Overview, String> {
    let version: Option<EngineVersion> = match api(&state) {
        Ok(a) => a.version().await.ok(),
        Err(_) => None,
    };
    Ok(Overview {
        engine_version: version.map(|v| v.version).unwrap_or_default(),
        memory_bytes: state.engine.memory_used().await,
        app_version: env!("CARGO_PKG_VERSION"),
        log_dir: config::paths::log_dir().display().to_string(),
    })
}

#[tauri::command]
pub async fn list_containers(state: State<'_, AppState>) -> Result<Vec<ContainerRow>, String> {
    api(&state)?.list_containers().await.map_err(|e| e.message)
}

#[tauri::command]
pub async fn list_images(state: State<'_, AppState>) -> Result<ImageList, String> {
    let (rows, total) = api(&state)?.list_images().await.map_err(|e| e.message)?;
    Ok(ImageList { rows, total_size: total, total_label: format_size(total) })
}

#[tauri::command]
pub async fn inspect_container(state: State<'_, AppState>, id: String) -> Result<ContainerDetail, String> {
    api(&state)?.inspect(&id).await.map_err(|e| e.message)
}

/// `start` | `stop` | `restart`
#[tauri::command]
pub async fn container_action(state: State<'_, AppState>, id: String, action: String) -> Result<(), String> {
    let a = api(&state)?;
    match action.as_str() {
        "start" => a.start_container(&id).await,
        "stop" => a.stop_container(&id).await,
        "restart" => a.restart_container(&id).await,
        other => return Err(format!("알 수 없는 동작: {other}")),
    }
    .map_err(|e| e.message)
}

fn register(state: &AppState, handle: tauri::async_runtime::JoinHandle<()>) -> u64 {
    let id = state.next_stream.fetch_add(1, Ordering::Relaxed);
    state.streams.lock().unwrap().insert(id, handle);
    id
}

/// 마지막 `tail`줄 + 새 로그를 `on_event`로 보낸다. 반환값은 `stream_close`에 쓰는 번호.
#[tauri::command]
pub async fn logs_open(state: State<'_, AppState>, id: String, tail: u32, on_event: Channel<LogEvent>) -> Result<u64, String> {
    let a = stream_api(&state)?;
    let handle = tauri::async_runtime::spawn(async move {
        let mut s = Box::pin(a.logs(&id, tail, true));
        let mut error = None;
        while let Some(chunk) = s.next().await {
            match chunk {
                Ok(lines) => {
                    if on_event.send(LogEvent { lines, ended: false, error: None }).is_err() {
                        return; // 화면이 닫음
                    }
                }
                Err(e) => {
                    error = Some(e.message);
                    break;
                }
            }
        }
        let _ = on_event.send(LogEvent { lines: vec![], ended: true, error });
    });
    Ok(register(&state, handle))
}

#[tauri::command]
pub async fn stats_open(state: State<'_, AppState>, id: String, on_event: Channel<StatsEvent>) -> Result<u64, String> {
    let a = stream_api(&state)?;
    let handle = tauri::async_runtime::spawn(async move {
        let mut s = Box::pin(a.stats(&id));
        let mut error = None;
        while let Some(item) = s.next().await {
            match item {
                Ok(stats) => {
                    if on_event.send(StatsEvent { stats: Some(stats), ended: false, error: None }).is_err() {
                        return;
                    }
                }
                Err(e) => {
                    error = Some(e.message);
                    break;
                }
            }
        }
        let _ = on_event.send(StatsEvent { stats: None, ended: true, error });
    });
    Ok(register(&state, handle))
}

#[tauri::command]
pub fn stream_close(state: State<'_, AppState>, stream: u64) {
    if let Some(h) = state.streams.lock().unwrap().remove(&stream) {
        h.abort();
    }
}

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> Settings {
    Settings { theme: state.config.lock().unwrap().theme.clone() }
}

#[tauri::command]
pub fn set_theme(state: State<'_, AppState>, theme: String) -> Result<(), String> {
    if theme != "dark" && theme != "light" {
        return Err(format!("알 수 없는 테마: {theme}"));
    }
    let mut cfg = state.config.lock().unwrap();
    cfg.theme = theme;
    cfg.save(&config::paths::config_file())
}
