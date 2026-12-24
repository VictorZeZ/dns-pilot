// No console window in any build; logs are shown inside the app.
#![windows_subsystem = "windows"]

mod app;
mod domain;
mod error;
mod journal;
mod platform;
mod ui;
mod update;

fn main() -> eframe::Result {
    // Checked before elevating, so a second copy never shows a UAC prompt.
    // The claim is released again to let the elevated copy take it.
    if platform::claim_instance().is_none() {
        platform::show_already_running();
        return Ok(());
    }
    // An elevated copy takes over if the user accepts the UAC prompt.
    if platform::relaunch_elevated() {
        return Ok(());
    }
    // Held until the app exits.
    let Some(_instance) = platform::claim_instance() else {
        platform::show_already_running();
        return Ok(());
    };
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size([444.0, 700.0])
            .with_resizable(false)
            .with_decorations(false)
            .with_transparent(true)
            .with_icon(eframe::egui::IconData {
                rgba: include_bytes!("../assets/icon.rgba").to_vec(),
                width: 256,
                height: 256,
            }),
        centered: true,
        // Waiting for vsync can make dragging a transparent window feel heavy.
        vsync: false,
        ..Default::default()
    };
    journal::add("DNS Pilot started");
    eframe::run_native(
        "DNS Pilot",
        options,
        Box::new(|cc| {
            egui_extras::install_image_loaders(&cc.egui_ctx);
            ui::theme::apply(&cc.egui_ctx);
            Ok(Box::new(app::DnsApp::new(
                cc.egui_ctx.clone(),
                platform::backend(),
            )))
        }),
    )
}
