// 릴리스 빌드에서는 콘솔 창 없이 GUI 서브시스템으로 실행한다.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    tauri::Builder::default()
        .run(tauri::generate_context!())
        .expect("Gorae 실행 실패");
}