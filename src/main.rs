// 릴리스 빌드에서는 콘솔 창 없이 GUI 서브시스템으로 실행한다.
// 디버그 빌드는 로그 확인을 위해 콘솔을 유지한다.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Gorae")
            .with_inner_size([960.0, 600.0])
            .with_min_inner_size([640.0, 400.0]),
        ..Default::default()
    };

    eframe::run_native(
        "Gorae",
        options,
        Box::new(|cc| {
            // 다크 테마를 기본으로 쓴다.
            cc.egui_ctx.set_theme(egui::Theme::Dark);
            Ok(Box::new(GoraeApp))
        }),
    )
}

/// 0단계 골격 앱. 이후 단계에서 ui 모듈로 대체한다.
struct GoraeApp;

impl eframe::App for GoraeApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ui, |ui| {
            ui.heading("Gorae");
            ui.label("Docker Engine manager for WSL2 (skeleton)");
        });
    }
}
