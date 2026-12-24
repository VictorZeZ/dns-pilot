//! Allows only one running copy of the app.

#[cfg(windows)]
mod imp {
    use windows_sys::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE};
    use windows_sys::Win32::System::Threading::CreateMutexW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(Some(0)).collect()
    }

    /// Holds the named mutex; dropping it releases the claim.
    pub struct InstanceGuard(HANDLE);

    impl Drop for InstanceGuard {
        fn drop(&mut self) {
            // SAFETY: the handle is valid and owned by this guard only.
            unsafe { CloseHandle(self.0) };
        }
    }

    /// Returns None when another copy is already running.
    pub fn claim_instance() -> Option<InstanceGuard> {
        let name = wide(r"Local\DnsPilot.SingleInstance");
        // SAFETY: the name is NUL-terminated; GetLastError is read right after the call.
        let (handle, error) = unsafe {
            let handle = CreateMutexW(std::ptr::null(), 0, name.as_ptr());
            (handle, GetLastError())
        };
        // Null means an elevated copy owns it and this process may not open it.
        if handle.is_null() {
            return None;
        }
        let guard = InstanceGuard(handle);
        (error != ERROR_ALREADY_EXISTS).then_some(guard)
    }

    pub fn show_already_running() {
        let text = wide("DNS Pilot is already running.");
        let title = wide("DNS Pilot");
        // SAFETY: both strings are NUL-terminated and outlive the call.
        unsafe {
            MessageBoxW(
                std::ptr::null_mut(),
                text.as_ptr(),
                title.as_ptr(),
                MB_OK | MB_ICONERROR,
            )
        };
    }
}

#[cfg(not(windows))]
mod imp {
    pub struct InstanceGuard;

    pub fn claim_instance() -> Option<InstanceGuard> {
        Some(InstanceGuard)
    }

    pub fn show_already_running() {}
}

pub use imp::{claim_instance, show_already_running};
