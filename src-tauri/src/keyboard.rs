use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use tauri::{Manager, WebviewWindow};
use windows_sys::Win32::Foundation::POINT;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetAncestor, GetCursorPos, GetForegroundWindow, WindowFromPoint, GA_ROOT,
};

const LOOKS: usize = 5;
const BETWEEN_LOOKS: Duration = Duration::from_millis(50);

static IN_PAGE: AtomicBool = AtomicBool::new(true);

pub(crate) fn follow(window: &tauri::Window, in_page: bool) {
    IN_PAGE.store(in_page, Ordering::Relaxed);
    if in_page {
        return;
    }
    let Some(window) = window.get_webview_window(window.label()) else {
        return;
    };
    take_back(
        window,
        |own| page_lost_keyboard(page_has_keyboard, window_in_front, own, BETWEEN_LOOKS),
        |window| window.as_ref().set_focus(),
    );
}

pub(crate) fn return_after_dialog(window: WebviewWindow) {
    take_back(
        window,
        |own| front_left_empty(window_in_front, window_under_mouse, own, BETWEEN_LOOKS),
        WebviewWindow::set_focus,
    );
}

fn take_back(
    window: WebviewWindow,
    lost: impl FnOnce(isize) -> bool + Send + 'static,
    focus: fn(&WebviewWindow) -> tauri::Result<()>,
) {
    let Ok(own) = window.hwnd().map(|own| own.0 as isize) else {
        return;
    };
    let _ = thread::Builder::new().spawn(move || {
        if lost(own) {
            let _ = focus(&window);
        }
    });
}

fn page_lost_keyboard(
    in_page: impl Fn() -> bool,
    front: impl Fn() -> isize,
    own: isize,
    between: Duration,
) -> bool {
    stays(|| !in_page() && front() == own, between)
}

fn front_left_empty(
    front: impl Fn() -> isize,
    under_mouse: impl Fn() -> isize,
    own: isize,
    between: Duration,
) -> bool {
    stays(|| front() == 0, between) && under_mouse() == own
}

fn stays(mut lost: impl FnMut() -> bool, between: Duration) -> bool {
    (0..LOOKS).all(|_| {
        thread::sleep(between);
        lost()
    })
}

fn page_has_keyboard() -> bool {
    IN_PAGE.load(Ordering::Relaxed)
}

fn window_in_front() -> isize {
    unsafe { GetForegroundWindow() as isize }
}

fn window_under_mouse() -> isize {
    let mut at = POINT { x: 0, y: 0 };
    unsafe {
        GetCursorPos(&mut at);
        GetAncestor(WindowFromPoint(at), GA_ROOT) as isize
    }
}

#[cfg(test)]
mod tests;
