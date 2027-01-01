use crate::shell_common::Notifier;

pub(crate) struct SystemNotifier;

impl Notifier for SystemNotifier {
    fn toast(&self, title: &str, body: &str) -> bool {
        let mut notification = notify_rust::Notification::new();
        notification.summary(title).body(body);
        if let Some(aumid) = crate::packaged_menu::current_aumid() {
            notification.app_id(&aumid);
        }
        notification.show().is_ok()
    }

    fn alert(&self, title: &str, body: &str) {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            MessageBoxW, MB_ICONERROR, MB_OK, MB_SETFOREGROUND, MB_TOPMOST,
        };

        fn to_wide(s: &str) -> Vec<u16> {
            std::ffi::OsStr::new(s)
                .encode_wide()
                .chain(std::iter::once(0))
                .collect()
        }

        let title = to_wide(title);
        let body = to_wide(body);
        unsafe {
            MessageBoxW(
                std::ptr::null_mut(),
                body.as_ptr(),
                title.as_ptr(),
                MB_OK | MB_ICONERROR | MB_TOPMOST | MB_SETFOREGROUND,
            );
        }
    }
}
