use serde_json::{Map, Value};
use tauri::{window::Color, Manager, Theme};

use crate::settings::read_settings;

mod frame;
mod state;

pub(crate) use state::{persist_at_exit, persist_window_state, track_window_bounds, NormalBounds};
use state::{position_is_kept, saved_position, visible_position};

const MAX_RESTORE_LOGICAL_SIZE: f64 = 8_192.0;
const MIN_RESTORE_LOGICAL_WIDTH: f64 = 560.0;
const MIN_RESTORE_LOGICAL_HEIGHT: f64 = 480.0;

fn clamp_logical_size(width: f64, height: f64) -> Option<(f64, f64)> {
    if !width.is_finite() || !height.is_finite() || width < 1.0 || height < 1.0 {
        return None;
    }
    let scale = (MAX_RESTORE_LOGICAL_SIZE / width.max(height)).min(1.0);
    Some((width * scale, height * scale))
}

fn fitted_logical_size(
    width: f64,
    height: f64,
    max_width: f64,
    max_height: f64,
) -> Option<(f64, f64)> {
    if !max_width.is_finite() || !max_height.is_finite() || max_width < 1.0 || max_height < 1.0 {
        return None;
    }
    let (width, height) = clamp_logical_size(width, height)?;
    Some((width.min(max_width), height.min(max_height)))
}

fn restore_minimum_size(max_width: f64, max_height: f64) -> (f64, f64) {
    (
        MIN_RESTORE_LOGICAL_WIDTH.min(max_width),
        MIN_RESTORE_LOGICAL_HEIGHT.min(max_height),
    )
}

fn minimum_with_frame(
    (width, height): (f64, f64),
    side_edges_width: u32,
    scale_factor: f64,
    frame_counts_toward_minimum: bool,
) -> (f64, f64) {
    if frame_counts_toward_minimum {
        let side_edges = side_edges_width as f64 / scale_factor;
        (width + side_edges, height + side_edges / 2.0)
    } else {
        (width, height)
    }
}

fn work_area_logical_size(
    area_width: u32,
    area_height: u32,
    frame_width: u32,
    frame_height: u32,
    scale_factor: f64,
) -> Option<(f64, f64)> {
    if !scale_factor.is_finite() || scale_factor <= 0.0 {
        return None;
    }
    let width = area_width.saturating_sub(frame_width) as f64 / scale_factor;
    let height = area_height.saturating_sub(frame_height) as f64 / scale_factor;
    (width >= 1.0 && height >= 1.0).then_some((width, height))
}

fn centered_position(
    area_x: i32,
    area_y: i32,
    area_width: u32,
    area_height: u32,
    window_width: u32,
    window_height: u32,
) -> tauri::PhysicalPosition<i32> {
    let x = area_x as i64 + ((area_width as i64 - window_width as i64) / 2).max(0);
    let y = area_y as i64 + ((area_height as i64 - window_height as i64) / 2).max(0);
    tauri::PhysicalPosition::new(
        x.clamp(i32::MIN as i64, i32::MAX as i64) as i32,
        y.clamp(i32::MIN as i64, i32::MAX as i64) as i32,
    )
}

fn centring_size(outer: Option<(u32, u32)>, inner: Option<(u32, u32)>) -> Option<(u32, u32)> {
    let known = |size: &(u32, u32)| size.0 > 0 && size.1 > 0;
    let inner = inner.filter(known);
    match (outer.filter(known), inner) {
        (Some(outer), Some(inner)) if outer.0 < inner.0 || outer.1 < inner.1 => Some(inner),
        (Some(outer), _) => Some(outer),
        (None, inner) => inner,
    }
}

fn window_theme(settings: &Map<String, Value>) -> Option<Theme> {
    match settings.get("theme").and_then(Value::as_str) {
        Some("light") => Some(Theme::Light),
        Some("dark") => Some(Theme::Dark),
        _ => None,
    }
}

fn window_background_color(theme: Theme) -> Color {
    if theme == Theme::Dark {
        Color(21, 21, 21, 255)
    } else {
        Color(232, 232, 232, 255)
    }
}

fn startup_background_theme(settings: &Map<String, Value>, system_theme: Theme) -> Theme {
    window_theme(settings).unwrap_or(system_theme)
}

pub(crate) fn follow_theme(window: &tauri::Window, theme: Theme) {
    let _ = window.set_background_color(Some(window_background_color(theme)));
}

pub(crate) fn restore_window(app: &tauri::AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        for (_, window) in app.webview_windows() {
            let _ = window.show();
        }
        return;
    };

    let settings = read_settings(app);
    let saved_theme = window_theme(&settings);
    if saved_theme.is_some() || !cfg!(target_os = "linux") {
        let _ = window.set_theme(saved_theme);
    }
    let system_theme = window.theme().unwrap_or(Theme::Light);
    let background_theme = startup_background_theme(&settings, system_theme);
    let _ = window.set_background_color(Some(window_background_color(background_theme)));
    let saved_size = settings
        .get("windowWidth")
        .and_then(Value::as_f64)
        .zip(settings.get("windowHeight").and_then(Value::as_f64));
    let position = saved_position(&settings).filter(|_| position_is_kept());
    let monitor = position
        .and_then(|(x, y)| window.monitor_from_point(x as f64, y as f64).ok().flatten())
        .or_else(|| window.current_monitor().ok().flatten())
        .or_else(|| window.primary_monitor().ok().flatten());
    let scale_factor = monitor
        .as_ref()
        .map(tauri::Monitor::scale_factor)
        .unwrap_or_else(|| window.scale_factor().unwrap_or(1.0));
    let scale_factor = if scale_factor.is_finite() && scale_factor > 0.0 {
        scale_factor
    } else {
        1.0
    };
    let default_size = app
        .config()
        .app
        .windows
        .first()
        .map(|window| (window.width, window.height));
    let (frame_width, frame_height) = window
        .outer_size()
        .ok()
        .zip(window.inner_size().ok())
        .map(|(outer, inner)| {
            (
                outer.width.saturating_sub(inner.width),
                outer.height.saturating_sub(inner.height),
            )
        })
        .unwrap_or((0, 0));
    let work_area_size = monitor.as_ref().and_then(|monitor| {
        let work_area = monitor.work_area();
        work_area_logical_size(
            work_area.size.width,
            work_area.size.height,
            frame_width,
            frame_height,
            scale_factor,
        )
    });

    if let Some((max_width, max_height)) = work_area_size {
        let (min_width, min_height) = minimum_with_frame(
            restore_minimum_size(max_width, max_height),
            frame_width,
            scale_factor,
            cfg!(windows),
        );
        let _ = window.set_min_size(Some(tauri::LogicalSize::new(min_width, min_height)));
    }

    let fit_size = |(width, height)| match work_area_size {
        Some((max_width, max_height)) => fitted_logical_size(width, height, max_width, max_height),
        None => clamp_logical_size(width, height),
    };
    let logical = saved_size
        .and_then(fit_size)
        .or_else(|| default_size.and_then(fit_size));
    if let Some((width, height)) = logical {
        let _ = window.set_size(tauri::LogicalSize::new(width, height));
    }

    let outer = window
        .outer_size()
        .ok()
        .map(|size| (size.width, size.height));
    let inner = window
        .inner_size()
        .ok()
        .map(|size| (size.width, size.height));
    let work_areas: Vec<_> = window
        .available_monitors()
        .unwrap_or_default()
        .iter()
        .map(|monitor| {
            let area = monitor.work_area();
            (
                area.position.x,
                area.position.y,
                area.size.width,
                area.size.height,
            )
        })
        .collect();
    let size = centring_size(outer, inner);
    let restored = position
        .zip(size)
        .and_then(|((x, y), (width, height))| visible_position(x, y, width, height, &work_areas));
    match (restored, monitor.as_ref(), size) {
        (Some(position), _, _) => {
            let _ = window.set_position(position);
        }
        (None, Some(monitor), Some((width, height))) => {
            let work_area = monitor.work_area();
            let position = centered_position(
                work_area.position.x,
                work_area.position.y,
                work_area.size.width,
                work_area.size.height,
                width,
                height,
            );
            let _ = window.set_position(position);
        }
        _ => {
            let _ = window.center();
        }
    }
    if let Some((width, height)) = logical.filter(|_| cfg!(windows)) {
        let _ = window.set_size(tauri::LogicalSize::new(width, height));
    }
    if settings.get("windowMaximized") == Some(&Value::Bool(true)) {
        let _ = window.maximize();
    }
    let _ = window.show();
}

#[cfg(test)]
mod tests;
