#[tauri::command]
pub(crate) fn announce(app: tauri::AppHandle, text: String) {
    let _ = app.run_on_main_thread(move || say(&text));
}

#[cfg(not(target_os = "linux"))]
fn say(_: &str) {}

#[cfg(target_os = "linux")]
fn say(text: &str) {
    use std::ffi::{c_char, c_uint, c_void, CStr, CString};

    #[link(name = "atk-1.0")]
    extern "C" {
        fn atk_get_root() -> *mut c_void;
        fn atk_object_get_type() -> usize;
    }
    #[link(name = "gobject-2.0")]
    extern "C" {
        fn g_signal_lookup(name: *const c_char, owner: usize) -> c_uint;
        fn g_signal_emit_by_name(instance: *mut c_void, signal: *const c_char, ...);
    }

    const SIGNAL: &CStr = c"announcement";
    let Ok(text) = CString::new(text) else {
        return;
    };
    unsafe {
        let root = atk_get_root();
        if !root.is_null() && g_signal_lookup(SIGNAL.as_ptr(), atk_object_get_type()) != 0 {
            g_signal_emit_by_name(root, SIGNAL.as_ptr(), text.as_ptr());
        }
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests;
