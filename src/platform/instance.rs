//! Allows only one running copy of the app.

#[cfg(windows)]
mod imp {
    use windows_sys::Win32::Foundation::{
        CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, LocalFree, WAIT_OBJECT_0,
    };
    use windows_sys::Win32::Security::Authorization::{
        ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
    };
    use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
    use windows_sys::Win32::System::Threading::{
        CreateEventW, CreateMutexW, EVENT_MODIFY_STATE, INFINITE, OpenEventW, SetEvent,
        WaitForSingleObject,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        ASFW_ANY, AllowSetForegroundWindow, MB_ICONERROR, MB_OK, MessageBoxW,
    };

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

    const RESTORE_EVENT: &str = r"Local\DnsPilot.Restore";
    /// Lets a copy that is not elevated yet signal the elevated one: signed-in
    /// users may only set the event, and the label admits medium integrity.
    const RESTORE_ACCESS: &str = "D:(A;;0x0002;;;IU)(A;;0x001F0003;;;BA)S:(ML;;NW;;;ME)";

    /// Asks the running copy to show its window. False if it cannot be reached.
    pub fn signal_restore() -> bool {
        let name = wide(RESTORE_EVENT);
        // SAFETY: the name is NUL-terminated and the handle is closed once.
        unsafe {
            let event = OpenEventW(EVENT_MODIFY_STATE, 0, name.as_ptr());
            if event.is_null() {
                return false;
            }
            // The other process may only take the foreground if we allow it.
            AllowSetForegroundWindow(ASFW_ANY);
            let sent = SetEvent(event) != 0;
            CloseHandle(event);
            sent
        }
    }

    /// Calls `restore` each time another copy is started.
    pub fn listen_for_restore(restore: impl Fn() + Send + 'static) {
        let name = wide(RESTORE_EVENT);
        let access = wide(RESTORE_ACCESS);
        let mut descriptor = std::ptr::null_mut();
        // SAFETY: the text is NUL-terminated and `descriptor` receives an
        // allocation that is freed below.
        let converted = unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                access.as_ptr(),
                SDDL_REVISION_1,
                &mut descriptor,
                std::ptr::null_mut(),
            )
        };
        if converted == 0 {
            return;
        }
        let attributes = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: descriptor,
            bInheritHandle: 0,
        };
        // SAFETY: the attributes and name outlive the call, and the descriptor
        // is not used after it is freed. The event resets itself after a wait.
        let event = unsafe {
            let event = CreateEventW(&attributes, 0, 0, name.as_ptr());
            LocalFree(descriptor);
            event
        };
        if event.is_null() {
            return;
        }
        // Handles are pointers, which cannot move between threads as such.
        let event = event as usize;
        std::thread::spawn(move || {
            // SAFETY: the handle stays open for the life of the process.
            while unsafe { WaitForSingleObject(event as HANDLE, INFINITE) } == WAIT_OBJECT_0 {
                restore();
            }
        });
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

    pub fn signal_restore() -> bool {
        false
    }

    pub fn listen_for_restore(_: impl Fn() + Send + 'static) {}
}

pub use imp::{claim_instance, listen_for_restore, show_already_running, signal_restore};
