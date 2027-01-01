use super::*;

fn theme_of(settings: Value) -> Option<Theme> {
    window_theme(&serde_json::from_value(settings).unwrap())
}

#[test]
fn a_saved_light_or_dark_theme_sets_the_window_theme() {
    assert_eq!(
        theme_of(serde_json::json!({ "theme": "light" })),
        Some(Theme::Light)
    );
    assert_eq!(
        theme_of(serde_json::json!({ "theme": "dark" })),
        Some(Theme::Dark)
    );
}

#[test]
fn any_other_theme_value_follows_the_system() {
    for settings in [
        serde_json::json!({}),
        serde_json::json!({ "theme": "system" }),
        serde_json::json!({ "theme": "Dark" }),
        serde_json::json!({ "theme": true }),
        serde_json::json!({ "theme": null }),
    ] {
        assert_eq!(theme_of(settings), None);
    }
}

#[test]
fn startup_background_matches_the_theme_frame() {
    assert_eq!(window_background_color(Theme::Dark), Color(21, 21, 21, 255));
    assert_eq!(
        window_background_color(Theme::Light),
        Color(232, 232, 232, 255)
    );
}

#[test]
fn a_saved_theme_overrides_the_system_theme_for_startup_background() {
    assert_eq!(
        startup_background_theme(
            &serde_json::from_value(serde_json::json!({ "theme": "dark" })).unwrap(),
            Theme::Light
        ),
        Theme::Dark
    );
    assert_eq!(
        startup_background_theme(
            &serde_json::from_value(serde_json::json!({ "theme": "light" })).unwrap(),
            Theme::Dark
        ),
        Theme::Light
    );
}

#[test]
fn system_or_invalid_saved_theme_uses_the_effective_system_theme() {
    for settings in [
        serde_json::json!({}),
        serde_json::json!({ "theme": "system" }),
        serde_json::json!({ "theme": "invalid" }),
    ] {
        assert_eq!(
            startup_background_theme(&serde_json::from_value(settings).unwrap(), Theme::Dark),
            Theme::Dark
        );
    }
}

#[test]
fn normal_sizes_pass_through_unchanged() {
    assert_eq!(clamp_logical_size(760.0, 480.0), Some((760.0, 480.0)));
    assert_eq!(
        clamp_logical_size(1_920.0, 1_080.0),
        Some((1_920.0, 1_080.0))
    );
}

#[test]
fn sizes_at_the_one_pixel_floor_pass() {
    assert_eq!(clamp_logical_size(1.0, 1.0), Some((1.0, 1.0)));
    assert_eq!(clamp_logical_size(1.0, 2_000.0), Some((1.0, 2_000.0)));
}

#[test]
fn sub_one_pixel_sizes_are_rejected() {
    assert_eq!(clamp_logical_size(0.5, 100.0), None);
    assert_eq!(clamp_logical_size(100.0, 0.5), None);
    assert_eq!(clamp_logical_size(0.0, 0.0), None);
}

#[test]
fn oversized_sizes_are_clamped_from_above() {
    assert_eq!(
        clamp_logical_size(16_384.0, 8_192.0),
        Some((8_192.0, 4_096.0))
    );
    assert_eq!(
        clamp_logical_size(4_096.0, 16_384.0),
        Some((2_048.0, 8_192.0))
    );
    assert_eq!(clamp_logical_size(16_384.0, 500.0), Some((8_192.0, 250.0)));
    assert_eq!(
        clamp_logical_size(8_192.0, 4_096.0),
        Some((8_192.0, 4_096.0))
    );
}

#[test]
fn clamping_preserves_aspect_ratio() {
    let (width, height) = clamp_logical_size(16_384.0, 4_096.0).unwrap();
    assert_eq!((width, height), (8_192.0, 2_048.0));
    assert_eq!(width / height, 4.0);
}

#[test]
fn a_saved_window_size_is_fitted_to_the_work_area() {
    let (width, height) = fitted_logical_size(1_536.0, 888.8, 1_520.0, 840.0).unwrap();
    assert!(width <= 1_520.0);
    assert!(height <= 840.0);
}

#[test]
fn the_default_window_size_is_fitted_to_the_work_area() {
    assert_eq!(
        fitted_logical_size(1_024.0, 640.0, 800.0, 500.0),
        Some((800.0, 500.0))
    );
}

#[test]
fn a_width_limited_size_keeps_a_height_that_already_fits() {
    assert_eq!(
        fitted_logical_size(1_200.0, 480.0, 700.0, 500.0),
        Some((700.0, 480.0))
    );
}

#[test]
fn startup_minimum_shrinks_only_when_the_work_area_requires_it() {
    assert_eq!(restore_minimum_size(1_523.2, 856.0), (560.0, 480.0));
    assert_eq!(restore_minimum_size(500.0, 430.0), (500.0, 430.0));
}

#[test]
fn centering_uses_signed_monitor_coordinates() {
    assert_eq!(
        centered_position(-1_920, -1_080, 1_920, 1_040, 1_472, 840),
        tauri::PhysicalPosition::new(-1_696, -980)
    );
}

#[test]
fn work_area_size_accounts_for_scale_and_window_frame() {
    assert_eq!(
        work_area_logical_size(1_920, 1_110, 16, 40, 1.25),
        Some((1_523.2, 856.0))
    );
    assert_eq!(
        work_area_logical_size(3_840, 2_160, 24, 60, 1.5),
        Some((2_544.0, 1_400.0))
    );
    assert_eq!(work_area_logical_size(1_920, 1_110, 16, 40, 0.0), None);
}

#[test]
fn non_finite_and_negative_sizes_are_rejected() {
    assert_eq!(clamp_logical_size(f64::NAN, 100.0), None);
    assert_eq!(clamp_logical_size(100.0, f64::NAN), None);
    assert_eq!(clamp_logical_size(f64::INFINITY, 100.0), None);
    assert_eq!(clamp_logical_size(100.0, f64::NEG_INFINITY), None);
    assert_eq!(clamp_logical_size(-5.0, 100.0), None);
    assert_eq!(clamp_logical_size(100.0, -5.0), None);
}

#[test]
fn a_zero_outer_size_centres_the_inner_size() {
    assert_eq!(
        centring_size(Some((0, 0)), Some((1_024, 640))),
        Some((1_024, 640))
    );
    assert_eq!(
        centring_size(Some((1_024, 0)), Some((1_024, 640))),
        Some((1_024, 640))
    );
}

#[test]
fn an_outer_size_smaller_than_the_inner_size_is_ignored() {
    assert_eq!(
        centring_size(Some((1_000, 640)), Some((1_024, 640))),
        Some((1_024, 640))
    );
}

#[test]
fn a_known_outer_size_is_centred_as_before() {
    assert_eq!(
        centring_size(Some((1_040, 680)), Some((1_024, 640))),
        Some((1_040, 680))
    );
    assert_eq!(centring_size(Some((1_040, 680)), None), Some((1_040, 680)));
}

#[test]
fn no_usable_size_falls_back_to_window_centring() {
    assert_eq!(centring_size(None, None), None);
    assert_eq!(centring_size(Some((0, 0)), None), None);
    assert_eq!(centring_size(Some((0, 0)), Some((0, 0))), None);
}

#[test]
fn the_default_window_centres_on_the_work_area() {
    let (width, height) = centring_size(Some((0, 0)), Some((1_024, 640))).unwrap();
    assert_eq!(
        centered_position(0, 0, 1_280, 1_024, width, height),
        tauri::PhysicalPosition::new(128, 192)
    );
    assert_eq!(
        centered_position(0, 0, 1_920, 1_080, width, height),
        tauri::PhysicalPosition::new(448, 220)
    );
}

#[test]
fn minimum_size_adds_the_side_edges_and_one_bottom_edge_where_the_system_counts_them() {
    assert_eq!(
        minimum_with_frame((560.0, 480.0), 18, 1.25, true),
        (574.4, 487.2)
    );
    assert_eq!(
        minimum_with_frame((560.0, 480.0), 18, 1.25, false),
        (560.0, 480.0)
    );
}

#[test]
fn a_system_theme_change_reaches_the_window_background() {
    assert!(include_str!("../lib.rs")
        .contains("tauri::WindowEvent::ThemeChanged(theme) => follow_theme(window, *theme)"));
}
