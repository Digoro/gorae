//! Tauri 연결층: 화면(React)이 부르는 명령과, 화면으로 보내는 이벤트.
//!
//! - 엔진 상태가 바뀌면 `engine-state` 이벤트
//! - 컨테이너·이미지가 바뀌면 `docker-changed` 이벤트(화면이 목록을 다시 읽는다)
//! - 로그·사용량은 화면이 연 채널로 스트리밍한다(`logs_open`/`stats_open`, 닫으면 중단)
//! - 트레이, 단일 인스턴스, 자동 시작, 첫 실행(배포판이 없을 때 위치를 고르는 화면)도 여기서 묶는다.
//!
//! 창 정책: 창은 필요할 때 만들고(`show_main_window`), 닫으면 파괴한다. 숨기기만 하면 WebView2 프로세스가
//! 그대로 남아 메모리를 잡기 때문이다(측정은 docs/ui.md). 마지막 창이 닫혀도 트레이 설정이 켜져 있으면 앱은 계속 돈다.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use futures_util::StreamExt;
use serde::Serialize;
use tauri::ipc::Channel;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, State, Wry};
use tauri_plugin_dialog::DialogExt;

use crate::autostart;
use crate::config::{self, Config};
use crate::drives;
use crate::integration::{self, Env};
use crate::docker::client::{DockerApi, EngineVersion};
use crate::docker::model::{format_size, ContainerDetail, ContainerRow, ImageRow, LogLine, StatsView};
use crate::docker::pull::{friendly_pull_error, friendly_remove_error, split_reference, PullTracker};
use crate::docker::watch::ChangeFeed;
use crate::engine::{self, Engine, EngineConfig, EngineState};

pub struct AppState {
    engine: Arc<Engine>,
    feed: ChangeFeed,
    config: Mutex<Config>,
    streams: Mutex<HashMap<u64, tauri::async_runtime::JoinHandle<()>>>,
    next_stream: AtomicU64,
    exiting: AtomicBool,
    /// 첫 실행 판정 결과. None이면 아직 확인 중. Some(true)면 배포판이 없어 위치 선택 화면이 필요하다.
    setup: tokio::sync::watch::Sender<Option<bool>>,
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
    pub autostart: bool,
    pub tray_on_close: bool,
    /// 엔진 데이터(배포판) 폴더. 배포판이 아직 없으면 설정된 다음 import 위치
    pub data_dir: String,
    /// VHD 크기(바이트). 배포판이 없으면 None
    pub data_size: Option<u64>,
    /// data_dir이 있는 드라이브의 여유 공간
    pub data_free: Option<u64>,
    /// data_dir이 Windows가 설치된 드라이브에 있는지
    pub data_on_system_drive: bool,
    /// 이 실행 파일의 버전. 엔진이 꺼져 있어도 알 수 있어야 한다(정보 화면).
    pub app_version: &'static str,
}

#[derive(Debug, Clone, Serialize)]
pub struct DriveDto {
    /// "D:"
    pub letter: String,
    /// 이 드라이브에서 쓸 기본 폴더
    pub path: String,
    pub free: u64,
    pub system: bool,
}

/// 프록시와 사내 CA 설정(화면에서 편집).
#[derive(Debug, Clone, Serialize, serde::Deserialize)]
pub struct NetworkDto {
    pub http_proxy: String,
    pub https_proxy: String,
    pub no_proxy: String,
    /// PEM 인증서 경로. 비우면 쓰지 않는다
    pub ca_cert: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct CleanResult {
    pub before: u64,
    pub after: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct LogEvent {
    pub lines: Vec<LogLine>,
    /// 스트림이 끝남(컨테이너가 멈췄거나 연결이 끊김)
    pub ended: bool,
    pub error: Option<String>,
}

/// 이미지 받기 진행 상황. `error`가 있으면 거기서 끝난다.
#[derive(Debug, Clone, Serialize)]
pub struct PullEvent {
    pub percent: Option<f32>,
    pub status: String,
    pub done: bool,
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
    // 자동 시작을 켜 둔 상태에서 설치 폴더가 바뀌었으면 Run 키의 경로를 맞춘다.
    if cfg.autostart {
        if let Ok(exe) = std::env::current_exe() {
            if autostart::registered_in(autostart::VALUE_NAME).as_deref() != Some(&autostart::command_line(&exe)) {
                if let Err(e) = autostart::set_enabled(true) {
                    tracing::warn!(error = %e, "자동 시작 경로를 갱신하지 못했습니다");
                }
            }
        }
    }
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
            setup: tokio::sync::watch::channel(None).0,
        }
    });
    let engine = state.engine.clone();
    let mut changes = state.feed.subscribe();
    app.manage(state);

    let tray = build_tray(app)?;

    // Docker 연동을 켜 둔 상태에서 설치 폴더·포트가 바뀌었으면 시작할 때 맞춘다.
    let want_integration = app.state::<AppState>().config.lock().unwrap().docker_integration;
    if want_integration {
        let port = engine.config().port;
        tauri::async_runtime::spawn_blocking(move || {
            let env = Env::system();
            let st = integration::status(&env, port);
            if st.cli_available && !st.enabled {
                if let Err(e) = integration::enable(&env, port) {
                    tracing::warn!(error = %e, "Docker 연동을 다시 맞추지 못했습니다");
                }
            }
        });
    }

    // 엔진 상태 → 화면, 트레이
    let h = app.clone();
    let e = engine.clone();
    let mut rx = engine.subscribe();
    tauri::async_runtime::spawn(async move {
        loop {
            let dto = engine_dto(&rx.borrow_and_update(), e.config().port);
            tray.update(&dto);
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

    // 로그인 자동 시작(--background)이면 창 없이 트레이로만 뜬다.
    let background = std::env::args().any(|a| a == autostart::BACKGROUND_ARG);
    if !background {
        show_main_window(app);
    }

    // 첫 실행(배포판 없음, 위치를 아직 안 골랐음)이면 위치를 고르는 화면을 띄우고 기다린다. 아니면 엔진을 바로 시작한다.
    // WSL 자체가 없거나 오류면 첫 실행으로 보지 않고 start()가 오류 패널을 만들게 한다.
    let h = app.clone();
    tauri::async_runtime::spawn(async move {
        // 설치기에서 이미 위치를 골랐으면(설정에 data_dir이 있으면) 다시 묻지 않고 그 위치에 만든다.
        let chosen = h.try_state::<AppState>().is_some_and(|st| st.config.lock().unwrap().data_dir.is_some());
        let needs = !chosen && engine::wsl::check_available().await.is_ok() && matches!(engine::wsl::distro_exists().await, Ok(false));
        if let Some(st) = h.try_state::<AppState>() {
            st.setup.send_replace(Some(needs));
        }
        if needs {
            tracing::info!("첫 실행: 데이터 위치 선택 대기");
            show_main_window(&h); // --background여도 사용자가 골라야 하므로 창을 연다
        } else {
            let _ = engine.start().await;
        }
    });
    Ok(())
}

// ---------------------------------------------------------------------------
// 창과 트레이

/// WebView2 런타임이 없거나 쓸 수 없을 때 흰 창 대신 이유와 해결 방법을 알린다(한 번만).
/// Windows 10에는 WebView2가 없는 PC가 있고, 회사 정책이 설치를 막기도 한다.
fn notify_webview_missing(detail: &str) {
    use std::sync::atomic::{AtomicBool, Ordering};
    static SHOWN: AtomicBool = AtomicBool::new(false);
    tracing::error!(detail, "WebView2 런타임을 사용할 수 없습니다");
    if SHOWN.swap(true, Ordering::SeqCst) {
        return;
    }
    let text = format!(
        "Gorae 화면을 띄우려면 Microsoft Edge WebView2 런타임이 필요한데 이 PC에서 찾을 수 없습니다.\n\n\
         설치: https://developer.microsoft.com/microsoft-edge/webview2 의 \"Evergreen Standalone Installer\"를 \
         관리자 권한으로 실행한 뒤 Gorae를 다시 실행하세요. 회사 PC에서 설치가 막혀 있으면 IT 담당자에게 \
         WebView2 런타임 설치를 요청하세요.\n\n(엔진은 화면과 상관없이 동작합니다. 자세한 내용: %LOCALAPPDATA%\\gorae\\logs)\n\n{detail}"
    );
    // 메시지 상자가 떠 있는 동안 이벤트 루프를 막지 않도록 별도 스레드에서 띄운다
    std::thread::spawn(move || {
        use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONWARNING, MB_OK};
        let wide = |s: &str| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
        // SAFETY: 두 버퍼는 NUL로 끝나고 호출이 끝날 때까지 살아 있다.
        unsafe { MessageBoxW(std::ptr::null_mut(), wide(&text).as_ptr(), wide("Gorae").as_ptr(), MB_OK | MB_ICONWARNING) };
    });
}

/// 메인 창을 보여 준다. 없으면(닫아서 파괴했으면) 설정(tauri.conf.json)대로 새로 만든다.
pub fn show_main_window(app: &AppHandle) {
    let h = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(w) = h.get_webview_window("main") {
            let _ = w.unminimize();
            let _ = w.show();
            let _ = w.set_focus();
            return;
        }
        let Some(cfg) = h.config().app.windows.first().cloned() else { return };
        if let Err(e) = tauri::webview_version() {
            notify_webview_missing(&e.to_string());
            return;
        }
        match tauri::WebviewWindowBuilder::from_config(&h, &cfg).and_then(|b| b.build()) {
            Ok(w) => {
                // 제목 표시줄은 앱 테마(설정)를 따른다. 지정하지 않으면 Windows 시스템 설정을 따라 어긋난다.
                let theme = h.state::<AppState>().config.lock().unwrap().theme.clone();
                let _ = w.set_theme(Some(to_window_theme(&theme)));
                let _ = w.set_focus();
            }
            Err(e) => {
                tracing::error!(error = %e, "창을 만들지 못했습니다");
                notify_webview_missing(&e.to_string());
            }
        }
    });
}

/// 트레이 메뉴의 항목들. 엔진 상태가 바뀔 때마다 `update`로 문구를 맞춘다.
struct TrayHandle {
    app: AppHandle,
    toggle: MenuItem<Wry>,
}

impl TrayHandle {
    fn update(&self, dto: &EngineDto) {
        let (text, enabled) = match dto.kind {
            "running" => ("엔진 중지", true),
            "stopped" | "error" => ("엔진 시작", true),
            _ => ("처리 중…", false),
        };
        let _ = self.toggle.set_text(text);
        let _ = self.toggle.set_enabled(enabled);
        if let Some(t) = self.app.tray_by_id("main") {
            let _ = t.set_tooltip(Some(format!("Gorae — {}", tray_status(dto))));
        }
    }
}

fn tray_status(dto: &EngineDto) -> String {
    match dto.kind {
        "running" => "엔진 실행 중".into(),
        "stopped" => "엔진 중지됨".into(),
        "error" => "엔진 오류".into(),
        _ if !dto.progress.is_empty() => dto.progress.clone(),
        _ => "처리 중".into(),
    }
}

fn build_tray(app: &AppHandle) -> tauri::Result<TrayHandle> {
    let open = MenuItem::with_id(app, "open", "Gorae 열기", true, None::<&str>)?;
    let toggle = MenuItem::with_id(app, "toggle", "처리 중…", false, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "종료", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &toggle, &PredefinedMenuItem::separator(app)?, &quit])?;
    let mut b = TrayIconBuilder::with_id("main")
        .tooltip("Gorae")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, ev| match ev.id().as_ref() {
            "open" => show_main_window(app),
            "toggle" => {
                let h = app.clone();
                tauri::async_runtime::spawn(async move {
                    let Some(st) = h.try_state::<AppState>() else { return };
                    match st.engine.state() {
                        EngineState::Running => {
                            let _ = st.engine.stop().await;
                        }
                        EngineState::Stopped | EngineState::Error(_) => {
                            let _ = st.engine.start().await;
                        }
                        _ => {}
                    }
                });
            }
            "quit" => app.exit(0), // ExitRequested → on_exit_requested가 엔진을 정상 종료한 뒤 끝낸다
            _ => {}
        })
        .on_tray_icon_event(|tray, ev| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = ev {
                show_main_window(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        b = b.icon(icon.clone());
    }
    b.build(app)?;
    Ok(TrayHandle { app: app.clone(), toggle })
}

/// 앱 종료 요청 처리. `code`가 None이면 마지막 창이 닫힌 것이고, Some이면 `exit()` 호출이다.
/// - 창만 닫힌 경우: 트레이 유지 설정이면 앱을 계속 둔다.
/// - 그 밖에는 엔진을 정상 종료(컨테이너 정지, dockerd 종료)한 뒤 끝낸다. 두 번째 호출은 무시한다.
pub fn on_exit_requested(app: &AppHandle, api: &tauri::ExitRequestApi, code: Option<i32>) {
    let Some(state) = app.try_state::<AppState>() else { return };
    if code.is_none() && !state.exiting.load(Ordering::SeqCst) && state.config.lock().unwrap().tray_on_close {
        api.prevent_exit();
        return;
    }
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

/// compose 프로젝트의 모든 컨테이너에 같은 동작을 한다. `start` | `stop` | `restart` | `remove`(실행 중이어도 지운다).
/// 하나가 실패해도 나머지는 계속하고, 실패한 것들을 모아서 알려 준다.
#[tauri::command]
pub async fn project_action(state: State<'_, AppState>, project: String, action: String) -> Result<(), String> {
    let a = api(&state)?;
    if !matches!(action.as_str(), "start" | "stop" | "restart" | "remove") {
        return Err(format!("알 수 없는 동작: {action}"));
    }
    let targets: Vec<(String, String)> = a
        .list_containers()
        .await
        .map_err(|e| e.message)?
        .into_iter()
        .filter(|c| c.project.as_deref() == Some(project.as_str()))
        .map(|c| (c.id, c.name))
        .collect();
    if targets.is_empty() {
        return Err(format!("'{project}' 프로젝트의 컨테이너를 찾지 못했습니다"));
    }
    let results = futures_util::future::join_all(targets.iter().map(|(id, _)| {
        let a = a.clone();
        let action = action.clone();
        let id = id.clone();
        async move {
            match action.as_str() {
                "start" => a.start_container(&id).await,
                "stop" => a.stop_container(&id).await,
                "restart" => a.restart_container(&id).await,
                _ => a.remove_container(&id, true).await,
            }
        }
    }))
    .await;
    let failed: Vec<String> = results
        .into_iter()
        .zip(&targets)
        .filter_map(|(r, (_, name))| r.err().map(|e| format!("{name}: {}", friendly_remove_error(&e.message))))
        .collect();
    if failed.is_empty() { Ok(()) } else { Err(failed.join("\n")) }
}

/// `http://localhost:8080/path` 또는 `http://127.0.0.1:8080` 에서 포트를 꺼낸다. 그 밖의 주소는 None.
fn localhost_port(url: &str) -> Option<u16> {
    url.strip_prefix("http://localhost:")
        .or_else(|| url.strip_prefix("http://127.0.0.1:"))
        .and_then(|rest| rest.split(['/', '?', '#']).next())
        .and_then(|p| p.parse::<u16>().ok())
}

/// 기본 브라우저로 `http://localhost:<포트>`를 연다. 이 PC의 게시 포트 말고는 열지 않는다.
#[tauri::command]
pub fn open_url(url: String) -> Result<(), String> {
    if localhost_port(&url).is_none() {
        return Err("localhost의 http 주소만 열 수 있습니다".into());
    }
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let wide = |s: &str| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
    // SAFETY: 두 버퍼는 NUL로 끝나고 호출이 끝날 때까지 살아 있다. 나머지 인자는 null 허용.
    let r = unsafe { ShellExecuteW(std::ptr::null_mut(), wide("open").as_ptr(), wide(&url).as_ptr(), std::ptr::null(), std::ptr::null(), SW_SHOWNORMAL) };
    // 32보다 크면 성공
    if (r as usize) > 32 { Ok(()) } else { Err("브라우저를 열지 못했습니다".into()) }
}

/// 컨테이너를 지운다. `force`면 실행 중이어도 정지하고 지운다.
#[tauri::command]
pub async fn container_remove(state: State<'_, AppState>, id: String, force: bool) -> Result<(), String> {
    let a = api(&state)?;
    a.remove_container(&id, force).await.map_err(|e| friendly_remove_error(&e.message))
}

/// 이미지를 지운다. 쓰는 컨테이너가 있으면 이유를 알려 준다.
#[tauri::command]
pub async fn image_remove(state: State<'_, AppState>, id: String) -> Result<(), String> {
    let a = api(&state)?;
    a.remove_image(&id, false).await.map_err(|e| friendly_remove_error(&e.message))
}

/// 태그 없는 이미지를 지우고 돌려받은 바이트 수를 돌려준다.
#[tauri::command]
pub async fn images_prune(state: State<'_, AppState>) -> Result<u64, String> {
    let a = api(&state)?;
    a.prune_dangling_images().await.map_err(|e| e.message)
}

/// 이미지를 받으면서 진행 상황을 `on_event`로 보낸다. 반환값은 `stream_close`에 쓰는 번호.
#[tauri::command]
pub async fn image_pull_open(state: State<'_, AppState>, reference: String, on_event: Channel<PullEvent>) -> Result<u64, String> {
    let (name, tag) = split_reference(&reference)?;
    let a = stream_api(&state)?;
    let handle = tauri::async_runtime::spawn(async move {
        let mut tracker = PullTracker::default();
        let mut last_sent = std::time::Instant::now() - std::time::Duration::from_secs(1);
        let mut engine_error: Option<String> = None;
        let result = a
            .pull_image(&name, &tag, |step| {
                if let Some(e) = step.error {
                    engine_error = Some(e);
                    return false;
                }
                tracker.update(step.id.as_deref(), step.status.as_deref(), step.current, step.total);
                // 진행 줄은 초당 수백 개 올 수 있어 화면으로는 0.12초에 한 번만 보낸다.
                if last_sent.elapsed() >= std::time::Duration::from_millis(120) {
                    last_sent = std::time::Instant::now();
                    let p = tracker.progress();
                    return on_event.send(PullEvent { percent: p.percent, status: p.status, done: false, error: None }).is_ok();
                }
                true
            })
            .await;
        let error = match (result, engine_error) {
            (Err(e), _) => Some(friendly_pull_error(&e.message)),
            (Ok(()), Some(m)) => Some(friendly_pull_error(&m)),
            (Ok(()), None) => None,
        };
        let done = error.is_none();
        let _ = on_event.send(PullEvent { percent: done.then_some(100.0), status: if done { "완료".into() } else { String::new() }, done, error });
    });
    Ok(register(&state, handle))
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

fn settings_of(state: &AppState) -> Settings {
    let cfg = state.config.lock().unwrap().clone();
    let dir = state.engine.data_dir();
    let sys = drives::fixed_drives().into_iter().find(|d| d.system).map(|d| d.letter);
    let on_system = dir.to_string_lossy().get(..2).is_some_and(|p| Some(p.to_ascii_uppercase()) == sys);
    Settings {
        theme: cfg.theme,
        autostart: cfg.autostart,
        tray_on_close: cfg.tray_on_close,
        data_dir: dir.display().to_string(),
        data_size: state.engine.data_size(),
        data_free: engine::free_space(&dir),
        data_on_system_drive: on_system,
        app_version: env!("CARGO_PKG_VERSION"),
    }
}

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> Settings {
    settings_of(&state)
}

fn save_config(state: &AppState, f: impl FnOnce(&mut Config)) -> Result<(), String> {
    let mut cfg = state.config.lock().unwrap();
    f(&mut cfg);
    cfg.save(&config::paths::config_file())
}

#[tauri::command]
pub fn set_theme(app: AppHandle, state: State<'_, AppState>, theme: String) -> Result<(), String> {
    if theme != "dark" && theme != "light" {
        return Err(format!("알 수 없는 테마: {theme}"));
    }
    let t = to_window_theme(&theme);
    save_config(&state, |c| c.theme = theme)?;
    // 열려 있는 창의 제목 표시줄도 바로 바꾼다
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.set_theme(Some(t));
    }
    Ok(())
}

fn to_window_theme(theme: &str) -> tauri::Theme {
    if theme == "light" { tauri::Theme::Light } else { tauri::Theme::Dark }
}

#[tauri::command]
pub fn set_autostart(state: State<'_, AppState>, on: bool) -> Result<(), String> {
    autostart::set_enabled(on)?; // 레지스트리 쓰기가 실패하면 설정도 바꾸지 않는다
    save_config(&state, |c| c.autostart = on)
}

#[tauri::command]
pub fn set_tray_on_close(state: State<'_, AppState>, on: bool) -> Result<(), String> {
    save_config(&state, |c| c.tray_on_close = on)
}

// ---------------------------------------------------------------------------
// 데이터 위치, 디스크 정리, 초기화, 첫 실행

#[tauri::command]
pub fn list_drives() -> Vec<DriveDto> {
    drives::fixed_drives()
        .into_iter()
        .map(|d| DriveDto { path: drives::default_path_on(&d).display().to_string(), letter: d.letter, free: d.free, system: d.system })
        .collect()
}

/// 폴더 선택 대화상자. 취소하면 None.
#[tauri::command]
pub async fn pick_folder(app: AppHandle) -> Option<String> {
    let picked = tauri::async_runtime::spawn_blocking(move || app.dialog().file().blocking_pick_folder()).await.ok()??;
    picked.into_path().ok().map(|p| p.display().to_string())
}

/// 엔진 데이터를 다른 폴더로 옮기고 엔진을 다시 시작한다.
/// 폴더 검증을 먼저 해서, 잘못된 폴더면 엔진을 멈추지 않고 돌려보낸다.
#[tauri::command]
pub async fn move_data(state: State<'_, AppState>, path: String) -> Result<String, String> {
    let engine = state.engine.clone();
    let new_dir = PathBuf::from(path);
    engine::validate_new_data_dir(&engine.data_dir(), &new_dir, engine.data_size().unwrap_or(0), engine::free_space(&new_dir))
        .map_err(|e| e.to_string())?;
    let was_running = engine.state().is_running();
    if was_running {
        engine.stop().await.map_err(|e| e.to_string())?;
    }
    let moved = engine.move_data(&new_dir).await;
    let result = match moved {
        Ok(dir) => save_config(&state, |c| c.data_dir = Some(dir.clone())).map(|_| dir.display().to_string()),
        Err(e) => Err(e.to_string()),
    };
    if was_running && result.is_ok() {
        let _ = engine.start().await; // 실패는 엔진 상태(오류 패널)로 나온다
    }
    result
}

/// 디스크 정리(fstrim → 중지 → compact → 재시작). 정리 전후 VHD 크기를 돌려준다.
#[tauri::command]
pub async fn clean_disk(state: State<'_, AppState>) -> Result<CleanResult, String> {
    let (before, after) = state.engine.clean_disk().await.map_err(|e| e.to_string())?;
    Ok(CleanResult { before, after })
}

/// 배포판을 지우고 새로 만든다. 이미지·컨테이너·볼륨이 모두 사라지므로 화면이 두 번 확인한 뒤에만 부른다.
#[tauri::command]
pub async fn reset_engine(state: State<'_, AppState>) -> Result<(), String> {
    state.engine.reset().await.map_err(|e| e.to_string())
}

/// 첫 실행 화면의 "취소": 앱을 끝낸다(엔진이 없으므로 바로 끝난다).
#[tauri::command]
pub fn quit_app(app: AppHandle) {
    app.exit(0);
}

/// 설정 › 정보의 "진단 정보 복사" 내용. 개인정보(프록시 자격 증명, Windows 사용자 이름)는 가린다.
#[tauri::command]
pub async fn diagnostics(state: State<'_, AppState>) -> Result<String, String> {
    use crate::diagnostics as d;
    let cfg = state.config.lock().unwrap().clone();
    let engine_cfg = state.engine.config();
    let dto = engine_dto(&state.engine.state(), engine_cfg.port);

    let mut engine = format!("상태: {}", dto.kind);
    if !dto.progress.is_empty() {
        engine.push_str(&format!(" ({})", dto.progress));
    }
    if let Some(e) = &dto.error {
        engine.push_str(&format!("\n오류: {}\n힌트: {}\n상세: {}", e.title, e.hint, e.detail));
    }
    engine.push_str(&format!("\n포트: 127.0.0.1:{}", engine_cfg.port));
    if let Ok(api) = api(&state) {
        match api.version().await {
            Ok(v) => engine.push_str(&format!("\nDocker Engine: {} (API {})", v.version, v.api_version)),
            Err(e) => engine.push_str(&format!("\nDocker Engine 버전 조회 실패: {}", e.message)),
        }
    }

    let proxy = |s: &str| if s.trim().is_empty() { "없음".to_string() } else { s.trim().to_string() };
    let settings = format!(
        "데이터 폴더: {}\n테마: {}\n자동 시작: {} / 창을 닫아도 트레이 유지: {} / docker 연동: {}\nHTTP 프록시: {}\nHTTPS 프록시: {}\nNO_PROXY: {}\n사내 CA: {}",
        state.engine.data_dir().display(),
        cfg.theme,
        cfg.autostart,
        cfg.tray_on_close,
        cfg.docker_integration,
        proxy(&cfg.http_proxy),
        proxy(&cfg.https_proxy),
        proxy(&cfg.no_proxy),
        cfg.ca_cert.as_ref().map_or("없음".to_string(), |p| p.display().to_string()),
    );

    let wsl_text = |r: Result<engine::wsl::WslOutput, engine::error::EngineError>| match r {
        Ok(o) => o.message(),
        Err(e) => format!("(실행 실패: {})", e.detail),
    };
    let wsl_version = wsl_text(engine::wsl::run(["--version"], std::time::Duration::from_secs(20)).await);
    let wsl_list = wsl_text(engine::wsl::run(["-l", "-v"], std::time::Duration::from_secs(20)).await);

    let log_dir = config::paths::log_dir();
    let gorae_log = d::latest_gorae_log(&log_dir)
        .map(|p| format!("{}\n{}", p.display(), d::tail_of_file(&p, 60)))
        .unwrap_or_else(|| "(로그 파일 없음)".to_string());
    let dockerd_log = d::tail_of_file(&log_dir.join("dockerd.log"), 40);

    let text = d::assemble(&[
        ("Gorae", format!("버전 {}", env!("CARGO_PKG_VERSION"))),
        ("Windows", d::windows_version().await),
        ("엔진", engine),
        ("설정", settings),
        ("wsl --version", wsl_version),
        ("wsl -l -v", wsl_list),
        ("gorae.log (끝부분)", gorae_log),
        ("dockerd.log (끝부분)", dockerd_log),
    ]);
    let user = std::env::var("USERNAME").unwrap_or_default();
    Ok(d::sanitize(&text, &user))
}

#[tauri::command]
pub fn open_log_dir() -> Result<(), String> {
    let dir = config::paths::log_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    std::process::Command::new("explorer.exe").arg(&dir).spawn().map(|_| ()).map_err(|e| e.to_string())
}

/// 첫 실행이면 true(배포판이 없어서 위치를 먼저 골라야 한다). 판정이 끝날 때까지 기다린다.
#[tauri::command]
pub async fn get_setup(state: State<'_, AppState>) -> Result<bool, String> {
    let mut rx = state.setup.subscribe();
    let v = rx.wait_for(|v| v.is_some()).await.map_err(|e| e.to_string())?;
    Ok(v.unwrap_or(false))
}

/// 첫 실행 설치: 고른 위치를 저장하고 엔진을 시작한다(시작 중 배포판이 그 위치에 만들어진다).
#[tauri::command]
pub async fn setup_install(state: State<'_, AppState>, path: String, integration: bool) -> Result<(), String> {
    let engine = state.engine.clone();
    let dir = engine.move_data(&PathBuf::from(path)).await.map_err(|e| e.to_string())?;
    save_config(&state, |c| c.data_dir = Some(dir))?;
    // docker 명령 연동은 실패해도 설치를 막지 않는다(설정에서 다시 켤 수 있다).
    if integration {
        if let Err(e) = apply_integration(&state, true).await {
            tracing::warn!(error = %e, "설치 중 Docker 연동 실패");
        }
    }
    state.setup.send_replace(Some(false));
    tauri::async_runtime::spawn(async move {
        let _ = engine.start().await;
    });
    Ok(())
}

// ---------------------------------------------------------------------------
// Docker 연동, 프록시·CA

#[tauri::command]
pub async fn get_integration(state: State<'_, AppState>) -> Result<integration::Status, String> {
    let port = state.engine.config().port;
    tauri::async_runtime::spawn_blocking(move || integration::status(&Env::system(), port)).await.map_err(|e| e.to_string())
}

async fn apply_integration(state: &AppState, on: bool) -> Result<integration::Status, String> {
    let port = state.engine.config().port;
    let st = tauri::async_runtime::spawn_blocking(move || {
        let env = Env::system();
        if on { integration::enable(&env, port)? } else { integration::disable(&env)? }
        Ok::<_, String>(integration::status(&env, port))
    })
    .await
    .map_err(|e| e.to_string())??;
    save_config(state, |c| c.docker_integration = on)?;
    Ok(st)
}

/// 터미널의 docker 명령 연동을 켜거나 끈다.
#[tauri::command]
pub async fn set_integration(state: State<'_, AppState>, on: bool) -> Result<integration::Status, String> {
    apply_integration(&state, on).await
}

#[tauri::command]
pub fn get_network(state: State<'_, AppState>) -> NetworkDto {
    let c = state.config.lock().unwrap();
    NetworkDto {
        http_proxy: c.http_proxy.clone(),
        https_proxy: c.https_proxy.clone(),
        no_proxy: c.no_proxy.clone(),
        ca_cert: c.ca_cert.as_ref().map(|p| p.display().to_string()).unwrap_or_default(),
    }
}

/// 프록시·CA를 검증하고 저장한다. 엔진에는 다음 시작부터 적용되므로 화면이 재시작을 안내한다.
#[tauri::command]
pub fn set_network(state: State<'_, AppState>, network: NetworkDto) -> Result<(), String> {
    let net = engine::network::Network {
        http_proxy: network.http_proxy.trim().to_string(),
        https_proxy: network.https_proxy.trim().to_string(),
        no_proxy: network.no_proxy.trim().to_string(),
        ca_cert: Some(network.ca_cert.trim()).filter(|s| !s.is_empty()).map(PathBuf::from),
    };
    net.validate()?;
    save_config(&state, |c| {
        c.http_proxy = net.http_proxy.clone();
        c.https_proxy = net.https_proxy.clone();
        c.no_proxy = net.no_proxy.clone();
        c.ca_cert = net.ca_cert.clone();
    })?;
    state.engine.set_network(net);
    Ok(())
}

/// 인증서 파일 선택 대화상자. 취소하면 None.
#[tauri::command]
pub async fn pick_ca_file(app: AppHandle) -> Option<String> {
    let picked = tauri::async_runtime::spawn_blocking(move || {
        app.dialog().file().add_filter("인증서 (PEM)", &["pem", "crt", "cer"]).blocking_pick_file()
    })
    .await
    .ok()??;
    picked.into_path().ok().map(|p| p.display().to_string())
}

#[cfg(test)]
mod open_url_tests {
    use super::localhost_port;

    #[test]
    fn only_local_http_ports_are_accepted() {
        assert_eq!(localhost_port("http://localhost:8080"), Some(8080));
        assert_eq!(localhost_port("http://127.0.0.1:3000/app?x=1"), Some(3000));
        assert_eq!(localhost_port("https://localhost:8443"), None);
        assert_eq!(localhost_port("http://evil.example.com:80"), None);
        assert_eq!(localhost_port("http://localhost:80@evil.com"), None);
        assert_eq!(localhost_port("http://localhost:99999"), None);
        assert_eq!(localhost_port("file:///C:/Windows/System32/calc.exe"), None);
    }
}
