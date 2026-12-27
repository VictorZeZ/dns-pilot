//! The notification area icon and the window it brings back.

/// What the user did with the tray icon.
pub enum TrayEvent {
    Open,
    /// Right click at this screen position, in physical pixels.
    Menu {
        x: i32,
        y: i32,
    },
}

/// The part of a screen not covered by the taskbar, in physical pixels.
#[derive(Debug, Clone, Copy)]
pub struct WorkArea {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

#[cfg(windows)]
mod imp {
    use super::{TrayEvent, WorkArea};
    use std::sync::Arc;
    use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::Graphics::Dwm::{
        DWMNCRP_DISABLED, DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE, DWMWA_NCRENDERING_POLICY,
        DWMWA_TRANSITIONS_FORCEDISABLED, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND,
        DWMWINDOWATTRIBUTE, DwmSetWindowAttribute,
    };
    use windows_sys::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint,
    };
    use windows_sys::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        FindWindowW, GWL_EXSTYLE, GWL_STYLE, GetWindowLongPtrW, SWP_FRAMECHANGED, SWP_NOACTIVATE,
        SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SetWindowLongPtrW, SetWindowPos, WM_NCACTIVATE,
        WM_NCCALCSIZE, WM_NCPAINT, WS_BORDER, WS_CAPTION, WS_EX_APPWINDOW, WS_EX_CLIENTEDGE,
        WS_EX_TOOLWINDOW, WS_EX_WINDOWEDGE, WS_MAXIMIZEBOX, WS_MINIMIZEBOX, WS_POPUP, WS_SYSMENU,
        WS_THICKFRAME,
    };
    use winit::window::Window;

    /// Shows and hides the main window from any thread, even while it is hidden
    /// and draws no frames.
    #[derive(Clone)]
    pub struct MainWindow(Option<Arc<Window>>);

    impl MainWindow {
        pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
            Self(cc.winit_window().cloned())
        }

        pub fn show(&self) {
            if let Some(window) = &self.0 {
                window.set_visible(true);
                window.set_minimized(false);
                window.focus_window();
            }
        }

        pub fn hide(&self) {
            if let Some(window) = &self.0 {
                window.set_visible(false);
            }
        }
    }

    /// The icon disappears when this is dropped.
    pub struct Tray {
        _icon: tray_icon::TrayIcon,
    }

    impl Tray {
        /// Must be called on the thread that runs the window's message loop.
        pub fn new(
            rgba: Vec<u8>,
            side: u32,
            on_event: impl Fn(TrayEvent) + Send + Sync + 'static,
        ) -> Result<Self, String> {
            TrayIconEvent::set_event_handler(Some(move |event| {
                let TrayIconEvent::Click {
                    button,
                    button_state: MouseButtonState::Up,
                    position,
                    ..
                } = event
                else {
                    return;
                };
                match button {
                    MouseButton::Left => on_event(TrayEvent::Open),
                    MouseButton::Right => on_event(TrayEvent::Menu {
                        x: position.x as i32,
                        y: position.y as i32,
                    }),
                    MouseButton::Middle => {}
                }
            }));
            let icon = Icon::from_rgba(rgba, side, side).map_err(|e| e.to_string())?;
            let icon = TrayIconBuilder::new()
                .with_icon(icon)
                .with_tooltip("DNS Pilot")
                .build()
                .map_err(|e| e.to_string())?;
            Ok(Self { _icon: icon })
        }
    }

    /// Turns a window of ours into a bare popup. winit keeps title bar styles
    /// on borderless windows, which lets Windows draw a frame, a shadow and
    /// caption buttons behind a transparent one. False until the window exists.
    pub fn make_bare_popup(title: &str) -> bool {
        let title: Vec<u16> = title.encode_utf16().chain(Some(0)).collect();
        // SAFETY: the title is NUL-terminated, and the handle is only used
        // while the window, which lives as long as the app, exists.
        unsafe {
            let window = FindWindowW(std::ptr::null(), title.as_ptr());
            if window.is_null() {
                return false;
            }
            let frame = WS_CAPTION
                | WS_BORDER
                | WS_SYSMENU
                | WS_THICKFRAME
                | WS_MINIMIZEBOX
                | WS_MAXIMIZEBOX;
            let style = GetWindowLongPtrW(window, GWL_STYLE) as u32;
            SetWindowLongPtrW(window, GWL_STYLE, ((style & !frame) | WS_POPUP) as isize);
            let extended = GetWindowLongPtrW(window, GWL_EXSTYLE) as u32;
            let extended = (extended | WS_EX_TOOLWINDOW)
                & !(WS_EX_APPWINDOW | WS_EX_WINDOWEDGE | WS_EX_CLIENTEDGE);
            SetWindowLongPtrW(window, GWL_EXSTYLE, extended as isize);
            // Runs before winit's handler. Installing it again changes nothing.
            SetWindowSubclass(window, Some(without_frame), FRAMELESS_SUBCLASS, 0);
            // Older Windows versions reject the newer attributes, harmlessly.
            set_dwm(window, DWMWA_NCRENDERING_POLICY, DWMNCRP_DISABLED);
            set_dwm(window, DWMWA_TRANSITIONS_FORCEDISABLED, 1);
            set_dwm(window, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND);
            set_dwm(window, DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE);
            SetWindowPos(
                window,
                std::ptr::null_mut(),
                0,
                0,
                0,
                0,
                SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
            );
            true
        }
    }

    const FRAMELESS_SUBCLASS: usize = 1;

    /// Gives the whole window to our drawing. winit's shadow mode, which egui
    /// turns on for borderless windows, keeps a row at the top that shows as a
    /// white line.
    unsafe extern "system" fn without_frame(
        window: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
        _: usize,
        _: usize,
    ) -> LRESULT {
        match message {
            // Zero leaves the client area equal to the window.
            WM_NCCALCSIZE if wparam != 0 => 0,
            WM_NCPAINT => 0,
            // winit learns about lost focus from this message, so it must pass
            // on. An lparam of -1 stops Windows repainting a title bar with it.
            // SAFETY: only the repaint region, which is ours to choose, changes.
            WM_NCACTIVATE => unsafe { DefSubclassProc(window, message, wparam, -1) },
            // SAFETY: the arguments are passed on exactly as received.
            _ => unsafe { DefSubclassProc(window, message, wparam, lparam) },
        }
    }

    /// # Safety
    /// `window` must be a live window handle.
    unsafe fn set_dwm<T>(window: HWND, attribute: DWMWINDOWATTRIBUTE, value: T) {
        // SAFETY: the value is valid for reads of the size passed.
        unsafe {
            DwmSetWindowAttribute(
                window,
                attribute as u32,
                (&raw const value).cast(),
                size_of::<T>() as u32,
            )
        };
    }

    pub fn work_area(x: i32, y: i32) -> Option<WorkArea> {
        // SAFETY: MONITORINFO is plain data, its size is set as required, and
        // the pointer is valid for the call.
        unsafe {
            let monitor = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
            let mut info: MONITORINFO = std::mem::zeroed();
            info.cbSize = size_of::<MONITORINFO>() as u32;
            (GetMonitorInfoW(monitor, &mut info) != 0).then_some(WorkArea {
                left: info.rcWork.left,
                top: info.rcWork.top,
                right: info.rcWork.right,
                bottom: info.rcWork.bottom,
            })
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::{TrayEvent, WorkArea};

    #[derive(Clone)]
    pub struct MainWindow;

    impl MainWindow {
        pub fn new(_: &eframe::CreationContext<'_>) -> Self {
            Self
        }
        pub fn show(&self) {}
        pub fn hide(&self) {}
    }

    pub struct Tray;

    impl Tray {
        pub fn new(
            _: Vec<u8>,
            _: u32,
            _: impl Fn(TrayEvent) + Send + Sync + 'static,
        ) -> Result<Self, String> {
            Err("The tray is not supported on this system.".into())
        }
    }

    pub fn work_area(_: i32, _: i32) -> Option<WorkArea> {
        None
    }

    pub fn make_bare_popup(_: &str) -> bool {
        false
    }
}

pub use imp::{MainWindow, Tray, make_bare_popup, work_area};
