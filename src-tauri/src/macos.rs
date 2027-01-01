use tauri::{AppHandle, CloseRequestApi, Emitter, Manager, RunEvent, Window};

use crate::commands::{opened_paths, LaunchPaths};

pub(crate) fn hide_instead_of_close(window: &Window, api: &CloseRequestApi) {
    api.prevent_close();
    let _ = window.app_handle().hide();
}

pub(crate) fn follow_finder_and_dock(app: &AppHandle, event: &RunEvent) {
    match event {
        RunEvent::Opened { urls } => {
            app.state::<LaunchPaths>().add(opened_paths(urls));
            let _ = app.emit("launch-paths-changed", ());
        }
        RunEvent::Reopen { .. } => {}
        _ => return,
    }
    let _ = app.show();
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}
