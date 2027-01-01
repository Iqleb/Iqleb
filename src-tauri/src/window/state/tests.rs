use serde_json::json;

use super::*;

const BOUNDS: Bounds = Bounds {
    width: 900.0,
    height: 620.5,
    x: -1_200,
    y: 40,
};
const PRIMARY: (i32, i32, u32, u32) = (0, 0, 1_920, 1_040);
const LEFT: (i32, i32, u32, u32) = (-1_920, 0, 1_920, 1_080);

fn settings(value: Value) -> Map<String, Value> {
    serde_json::from_value(value).unwrap()
}

fn position(x: i32, y: i32) -> Option<tauri::PhysicalPosition<i32>> {
    Some(tauri::PhysicalPosition::new(x, y))
}

#[test]
fn the_patch_holds_the_normal_bounds_and_the_maximised_flag() {
    assert_eq!(
        window_state_patch(Some(BOUNDS), true, true),
        json!({
            "windowWidth": 900.0,
            "windowHeight": 620.5,
            "windowX": -1_200,
            "windowY": 40,
            "windowMaximized": true,
        })
    );
    assert_eq!(
        window_state_patch(Some(BOUNDS), false, true)["windowMaximized"],
        false
    );
}

#[test]
fn a_window_that_was_never_normal_saves_only_the_maximised_flag() {
    assert_eq!(
        window_state_patch(None, true, true),
        json!({ "windowMaximized": true })
    );
}

#[test]
fn only_the_end_of_the_app_saves_the_state_of_a_window_still_open() {
    assert!(ends_the_app(&RunEvent::Exit));
    assert!(!ends_the_app(&RunEvent::Ready));
    assert!(!ends_the_app(&RunEvent::MainEventsCleared));
}

#[test]
fn no_position_is_saved_where_the_compositor_places_windows() {
    assert_eq!(
        window_state_patch(Some(BOUNDS), false, false),
        json!({
            "windowWidth": 900.0,
            "windowHeight": 620.5,
            "windowMaximized": false,
        })
    );
}

#[test]
fn only_linux_under_wayland_drops_the_position() {
    assert!(!keeps_position("linux", true));
    assert!(keeps_position("linux", false));
    assert!(keeps_position("windows", true));
    assert!(keeps_position("windows", false));
    assert!(keeps_position("macos", true));
}

#[test]
fn a_saved_position_needs_both_whole_coordinates() {
    assert_eq!(
        saved_position(&settings(json!({ "windowX": -8, "windowY": 12 }))),
        Some((-8, 12))
    );
    for incomplete in [
        json!({}),
        json!({ "windowX": 10 }),
        json!({ "windowY": 10 }),
        json!({ "windowX": 10.5, "windowY": 10 }),
        json!({ "windowX": "10", "windowY": 10 }),
        json!({ "windowX": 10, "windowY": null }),
        json!({ "windowX": 4_294_967_296_i64, "windowY": 10 }),
        json!({ "windowX": 10, "windowY": -4_294_967_296_i64 }),
    ] {
        assert_eq!(
            saved_position(&settings(incomplete.clone())),
            None,
            "{incomplete}"
        );
    }
}

#[test]
fn a_position_inside_a_work_area_is_restored_unchanged() {
    assert_eq!(
        visible_position(100, 80, 1_024, 640, &[PRIMARY]),
        position(100, 80)
    );
    assert_eq!(
        visible_position(-1_500, 200, 1_024, 640, &[PRIMARY, LEFT]),
        position(-1_500, 200)
    );
    assert_eq!(
        visible_position(0, 0, 1_920, 1_040, &[PRIMARY]),
        position(0, 0)
    );
}

#[test]
fn a_partly_visible_window_is_pulled_inside_its_work_area() {
    assert_eq!(
        visible_position(1_500, 900, 1_024, 640, &[PRIMARY]),
        position(896, 400)
    );
    assert_eq!(
        visible_position(-8, -8, 1_024, 640, &[PRIMARY]),
        position(0, 0)
    );
    assert_eq!(
        visible_position(-2_000, 600, 1_024, 640, &[PRIMARY, LEFT]),
        position(-1_920, 440)
    );
}

#[test]
fn a_window_larger_than_the_work_area_starts_at_its_origin() {
    assert_eq!(
        visible_position(300, 200, 2_400, 1_400, &[PRIMARY]),
        position(0, 0)
    );
}

#[test]
fn a_position_on_no_live_monitor_is_not_restored() {
    assert_eq!(visible_position(-1_500, 200, 1_024, 640, &[PRIMARY]), None);
    assert_eq!(visible_position(1_920, 0, 1_024, 640, &[PRIMARY]), None);
    assert_eq!(visible_position(0, 1_040, 1_024, 640, &[PRIMARY]), None);
    assert_eq!(visible_position(-1_024, 0, 1_024, 640, &[PRIMARY]), None);
    assert_eq!(visible_position(100, 80, 1_024, 640, &[]), None);
}

#[test]
fn extreme_coordinates_do_not_overflow() {
    assert_eq!(
        visible_position(i32::MAX, i32::MAX, u32::MAX, u32::MAX, &[PRIMARY]),
        None
    );
    assert_eq!(
        visible_position(i32::MIN, i32::MIN, u32::MAX, u32::MAX, &[PRIMARY]),
        position(0, 0)
    );
}

#[test]
fn the_tracked_bounds_start_empty() {
    assert_eq!(*NormalBounds::default().0.lock().unwrap(), None);
}
