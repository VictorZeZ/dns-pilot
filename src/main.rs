#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod domain;
mod error;
mod platform;
mod ui;

fn main() -> eframe::Result {
    // An elevated copy takes over if the user accepts the UAC prompt.
    if platform::relaunch_elevated() {
        return Ok(());
    }
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size([420.0, 620.0])
            .with_resizable(false)
            .with_decorations(false),
        centered: true,
        ..Default::default()
    };
    eframe::run_native(
        "DNS Pilot",
        options,
        Box::new(|cc| {
            egui_extras::install_image_loaders(&cc.egui_ctx);
            ui::theme::apply(&cc.egui_ctx);
            Ok(Box::new(app::DnsApp::new(cc.egui_ctx.clone(), platform::backend())))
        }),
    )
}
