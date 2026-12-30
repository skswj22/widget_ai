use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use windows::{
    Win32::{
        Foundation::{ERROR_ALREADY_EXISTS, GetLastError, HANDLE, WAIT_OBJECT_0},
        System::Threading::{CreateEventW, INFINITE, SetEvent, WaitForSingleObject},
        UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow},
    },
    core::HSTRING,
};

/// Held by the one running widget. Windows drops the event when the process ends, even in a crash.
pub struct Instance(Option<OwnedHandle>);

/// `None` when a widget is already running. That one is told to show itself instead.
pub fn claim(name: &str) -> Option<Instance> {
    // Freed after GetLastError, so nothing comes between the two calls.
    let name = HSTRING::from(name);
    unsafe {
        let created = CreateEventW(None, false, false, &name);
        let running = GetLastError() == ERROR_ALREADY_EXISTS;
        // Without the event, a second widget is still better than none.
        let Ok(event) = created else {
            return Some(Instance(None));
        };
        let owned = OwnedHandle::from_raw_handle(event.0);
        if !running {
            return Some(Instance(Some(owned)));
        }
        // Only the process the user just started may hand over the right to come to the front.
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        let _ = SetEvent(event);
        None
    }
}

impl Instance {
    /// Calls `show` each time another start was turned away, including any before this call.
    pub fn on_repeat(self, show: impl Fn() + Send + 'static) {
        let Some(event) = self.0 else { return };
        std::thread::spawn(move || {
            let handle = HANDLE(event.as_raw_handle());
            while unsafe { WaitForSingleObject(handle, INFINITE) } == WAIT_OBJECT_0 {
                show();
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{sync::mpsc, time::Duration};

    // The name differs from the app's, so a widget that is running is left alone.
    #[test]
    fn second_claim_signals_first() {
        let name = format!("Local\\widget_ai-test-{}", std::process::id());
        let first = claim(&name).unwrap();
        // Sent before the first one is ready to listen.
        assert!(claim(&name).is_none());
        let (sender, shown) = mpsc::channel();
        first.on_repeat(move || sender.send(()).unwrap());
        let soon = Duration::from_secs(1);
        assert!(shown.recv_timeout(soon).is_ok());
        assert!(claim(&name).is_none());
        assert!(shown.recv_timeout(soon).is_ok());
        assert!(shown.try_recv().is_err());
    }
}
