// 릴리스 빌드에서는 콘솔 창 없이 GUI 서브시스템으로 실행한다.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use gorae::{app, config, logging};

fn main() {
    // 로그 파일 쓰기 스레드가 앱이 끝날 때까지 살아 있어야 한다.
    let _log_guard = logging::init(&config::paths::log_dir());

    let result = tauri::Builder::default()
        // 두 번째 실행은 이미 떠 있는 Gorae의 창을 앞으로 가져오고 끝낸다. 가장 먼저 등록해야 한다.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| app::show_main_window(app)))
        .plugin(tauri_plugin_dialog::init())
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
            app::set_autostart,
            app::set_tray_on_close,
            app::list_drives,
            app::pick_folder,
            app::move_data,
            app::clean_disk,
            app::reset_engine,
            app::open_log_dir,
            app::quit_app,
            app::get_integration,
            app::set_integration,
            app::get_network,
            app::set_network,
            app::pick_ca_file,
            app::get_setup,
            app::setup_install,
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
        if let tauri::RunEvent::ExitRequested { api, code, .. } = event {
            app::on_exit_requested(handle, &api, code);
        }
    });
}