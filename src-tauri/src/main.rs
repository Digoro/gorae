// 릴리스 빌드에서는 콘솔 창 없이 GUI 서브시스템으로 실행한다.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use gorae::{app, cli, config, logging};

fn main() {
    // 로그 파일 쓰기 스레드가 앱이 끝날 때까지 살아 있어야 한다.
    let _log_guard = logging::init(&config::paths::log_dir());

    // 설치기가 부르는 명령(창 없음). 일반 실행이면 아래로 계속한다.
    let args: Vec<String> = std::env::args().skip(1).collect();
    match cli::parse(&args) {
        Ok(Some(cli::Command::Quit)) => {
            // 실행 중인 Gorae가 없으면 할 일이 없다. 있으면 아래 단일 인스턴스 플러그인이 그쪽으로 전달한다.
            if !cli::hold_app_mutex() {
                return;
            }
        }
        Ok(Some(cmd)) => {
            let code = match cli::run(&cmd) {
                Ok(()) => 0,
                Err(e) => {
                    tracing::error!(error = %e, ?cmd, "설치 명령 실패");
                    1
                }
            };
            std::process::exit(code);
        }
        Ok(None) => {
            cli::hold_app_mutex();
        }
        Err(e) => {
            tracing::error!(error = %e, "명령줄 오류");
            std::process::exit(2);
        }
    }

    let result = tauri::Builder::default()
        // 두 번째 실행은 이미 떠 있는 Gorae의 창을 앞으로 가져오고 끝낸다. 가장 먼저 등록해야 한다.
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            if args.iter().any(|a| a == cli::QUIT_ARG) {
                app.exit(0); // 엔진을 정상 종료한 뒤 끝난다(on_exit_requested)
            } else {
                app::show_main_window(app);
            }
        }))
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
            app::container_remove,
            app::project_action,
            app::open_url,
            app::image_remove,
            app::images_prune,
            app::list_volumes,
            app::volume_remove,
            app::volumes_prune,
            app::image_pull_open,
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
            app::diagnostics,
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