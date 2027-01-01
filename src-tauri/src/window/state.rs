use std::sync::{Mutex, PoisonError};

use serde_json::{Map, Value};
use tauri::{AppHandle, Manager, RunEvent};

use super::frame::logical_size;
use crate::settings::update_settings;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Bounds {
    width: f64,
    height: f64,
    x: i32,
    y: i32,
}

#[derive(Default)]
pub(crate) struct NormalBounds(Mutex<Option<Bounds>>);

fn keeps_position(os: &str, wayland: bool) -> bool {
    os != "linux" || !wayland
}

pub(super) fn position_is_kept() -> bool {
    keeps_position(
        std::env::consts::OS,
        std::env::var_os("WAYLAND_DISPLAY").is_some(),
    )
}

fn window_state_patch(bounds: Option<Bounds>, maximized: bool, with_position: bool) -> Value {
    let mut patch = Map::new();
    patch.insert("windowMaximized".into(), maximized.into());
    if let Some(bounds) = bounds {
        patch.insert("windowWidth".into(), bounds.width.into());
        patch.insert("windowHeight".into(), bounds.height.into());
        if with_position {
            patch.insert("windowX".into(), bounds.x.into());
            patch.insert("windowY".into(), bounds.y.into());
        }
    }
    Value::Object(patch)
}

pub(super) fn saved_position(settings: &Map<String, Value>) -> Option<(i32, i32)> {
    let coordinate = |key: &str| {
        settings
            .get(key)
            .and_then(Value::as_i64)
            .and_then(|value| i32::try_from(value).ok())
    };
    coordinate("windowX").zip(coordinate("windowY"))
}

pub(super) fn visible_position(
    x: i32,
    y: i32,
    width: u32,
    height: u32,
    work_areas: &[(i32, i32, u32, u32)],
) -> Option<tauri::PhysicalPosition<i32>> {
    let end = |start: i32, span: u32| start as i64 + span as i64;
    let overlaps = |start: i32, span: u32, area_start: i32, area_span: u32| {
        (start as i64) < end(area_start, area_span) && end(start, span) > area_start as i64
    };
    let (area_x, area_y, area_width, area_height) =
        *work_areas
            .iter()
            .find(|(area_x, area_y, area_width, area_height)| {
                overlaps(x, width, *area_x, *area_width)
                    && overlaps(y, height, *area_y, *area_height)
            })?;
    let clamp = |value: i32, start: i32, span: u32, size: u32| {
        let last = (end(start, span) - size as i64).max(start as i64);
        (value as i64).clamp(start as i64, last) as i32
    };
    Some(tauri::PhysicalPosition::new(
        clamp(x, area_x, area_width, width),
        clamp(y, area_y, area_height, height),
    ))
}

#[cfg(windows)]
fn zoomed_or_iconic(window: &tauri::Window) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{IsIconic, IsZoomed};
    window.hwnd().is_ok_and(|hwnd| {
        let hwnd = hwnd.0 as _;
        unsafe { IsZoomed(hwnd) != 0 || IsIconic(hwnd) != 0 }
    })
}

#[cfg(not(windows))]
fn zoomed_or_iconic(_window: &tauri::Window) -> bool {
    false
}

pub(crate) fn track_window_bounds(window: &tauri::Window) {
    let normal = !zoomed_or_iconic(window)
        && [
            window.is_maximized(),
            window.is_minimized(),
            window.is_fullscreen(),
        ]
        .iter()
        .all(|state| matches!(state, Ok(false)));
    let scale = window.scale_factor().unwrap_or(1.0).max(f64::MIN_POSITIVE);
    if let (true, Ok(size), Ok(position)) = (normal, window.inner_size(), window.outer_position()) {
        let (width, height) = logical_size(size, scale);
        let bounds = Bounds {
            width,
            height,
            x: position.x,
            y: position.y,
        };
        *window
            .state::<NormalBounds>()
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(bounds);
    }
}

pub(crate) fn persist_window_state(window: &tauri::Window) {
    track_window_bounds(window);
    let bounds = *window
        .state::<NormalBounds>()
        .0
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    let patch = window_state_patch(
        bounds,
        window.is_maximized().unwrap_or(false),
        position_is_kept(),
    );
    let _ = update_settings(window.app_handle(), patch);
}

fn ends_the_app(event: &RunEvent) -> bool {
    matches!(event, RunEvent::Exit)
}

pub(crate) fn persist_at_exit(app: &AppHandle, event: &RunEvent) {
    if !ends_the_app(event) {
        return;
    }
    if let Some(window) = app.get_webview_window("main") {
        persist_window_state(&window.as_ref().window());
    }
}

#[cfg(test)]
mod tests;
