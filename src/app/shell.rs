//! The window's life outside its frames: tray icon, closing and quitting.
use crate::journal;
use crate::platform::{self, MainWindow, Tray, TrayEvent, WorkArea};
use eframe::egui::{self, ViewportCommand};
use std::sync::mpsc;

const ICON: &[u8] = include_bytes!("../../assets/icon.rgba");
const ICON_SIDE: u32 = 256;
pub const TRAY_MENU_TITLE: &str = "DNS Pilot menu";

/// A question waiting in front of the window.
#[derive(Debug, Clone, Copy)]
pub enum Prompt {
    /// Tray or exit.
    Close { remember: bool },
    /// Exiting would stop a running task. `remember` stores "Exit" if confirmed.
    StopTask { remember: bool },
}

/// The open tray menu.
#[derive(Debug, Clone, Copy)]
pub struct TrayMenu {
    /// Where it was asked for, in physical pixels.
    pub cursor: (i32, i32),
    pub area: Option<WorkArea>,
    /// Set once focused, so that losing focus afterwards closes it.
    pub focused: bool,
    /// Set once the window has been moved to the cursor.
    pub placed: bool,
    /// Animating out. It is removed once that has finished.
    pub closing: bool,
}

pub struct Shell {
    window: MainWindow,
    tray: Option<Tray>,
    menus: mpsc::Receiver<(i32, i32)>,
    quitting: bool,
    close_sent: bool,
    menu_prepared: bool,
}

impl Shell {
    pub fn new(ctx: &egui::Context, window: MainWindow) -> Self {
        let (tx, menus) = mpsc::channel();
        let (shown, repaint) = (window.clone(), ctx.clone());
        let tray = Tray::new(ICON.to_vec(), ICON_SIDE, move |event| {
            match event {
                TrayEvent::Open => shown.show(),
                // A send error only means the app is already closing.
                TrayEvent::Menu { x, y } => drop(tx.send((x, y))),
            }
            repaint.request_repaint();
        });
        let tray = tray
            .map_err(|e| journal::add(format!("Error: Could not create the tray icon: {e}")))
            .ok();
        let (shown, repaint) = (window.clone(), ctx.clone());
        platform::listen_for_restore(move || {
            shown.show();
            repaint.request_repaint();
        });
        Self {
            window,
            tray,
            menus,
            quitting: false,
            close_sent: false,
            menu_prepared: false,
        }
    }

    pub fn has_tray(&self) -> bool {
        self.tray.is_some()
    }

    pub fn show(&self) {
        self.window.show();
    }

    pub fn hide(&self) {
        self.window.hide();
    }

    /// Strips the system frame from the waiting menu window, once it exists.
    pub fn prepare_menu_window(&mut self) {
        if self.tray.is_some() && !self.menu_prepared {
            self.menu_prepared = platform::make_bare_popup(TRAY_MENU_TITLE);
        }
    }

    /// A menu requested since the last call.
    pub fn menu_request(&self, ctx: &egui::Context) -> Option<TrayMenu> {
        let (x, y) = self.menus.try_iter().last()?;
        // A hidden window runs no UI pass unless asked, and the menu needs one.
        ctx.send_viewport_cmd(ViewportCommand::RequestPaintWhileHidden);
        ctx.request_repaint();
        platform::make_bare_popup(TRAY_MENU_TITLE);
        Some(TrayMenu {
            cursor: (x, y),
            area: platform::work_area(x, y),
            focused: false,
            placed: false,
            closing: false,
        })
    }

    pub fn quit(&mut self, ctx: &egui::Context) {
        self.quitting = true;
        ctx.request_repaint();
    }

    pub fn is_quitting(&self) -> bool {
        self.quitting
    }

    /// Closes the window once quitting and nothing is left to wait for.
    pub fn finish_quit(&mut self, ctx: &egui::Context, idle: bool) {
        if self.quitting && idle && !self.close_sent {
            self.close_sent = true;
            ctx.send_viewport_cmd(ViewportCommand::Close);
            // A hidden window only acts on the command in another pass.
            ctx.request_repaint();
        }
    }
}
