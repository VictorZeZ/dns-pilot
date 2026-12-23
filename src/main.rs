#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod domain;
mod error;
mod platform;
mod ui;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size([420.0, 580.0])
            .with_min_inner_size([380.0, 540.0]),
        centered: true,
        ..Default::default()
    };
    eframe::run_native(
        "DNS Pilot",
        options,
        Box::new(|cc| {
            ui::theme::apply(&cc.egui_ctx);
            Ok(Box::new(app::DnsApp::new(cc.egui_ctx.clone(), platform::backend())))
        }),
    )
}
