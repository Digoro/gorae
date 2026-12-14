// 릴리스 빌드에서는 콘솔 창 없이 GUI 서브시스템으로 실행한다.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use gorae::{app, config, logging};

fn main() {
    // 로그 파일 쓰기 스레드가 앱이 끝날 때까지 살아 있어야 한다.
    let _log_guard = logging::init(&config::paths::log_dir());

    let result = tauri::Builder::default()
        .setup(|tauri_app| app::setup(tauri_app.handle()))
        .invoke_handler(tauri::generate_handler![
            app::get_engine,
            app::engine_start,
            app::engine_stop,
            app::get_overview,
            app::list_containers,
            app::list_images,
            app::inspect_container,
            app::container_action,
            app::logs_open,
            app::stats_open,
            app::stream_close,
            app::get_settings,
            app::set_theme,
        ])
        .build(tauri::generate_context!());
    let tauri_app = match result {
        Ok(a) => a,
        Err(e) => {
            tracing::error!(error = %e, "Gorae 실행 실패");
            eprintln!("Gorae 실행 실패: {e}");
            std::process::exit(1);
        }
    };
    tauri_app.run(|handle, event| {
        if let tauri::RunEvent::ExitRequested { api, .. } = event {
            app::on_exit_requested(handle, &api);
        }
    });
}