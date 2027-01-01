use super::*;

#[test]
fn a_step_that_stops_is_a_damaged_drawing() {
    let mut inside = false;
    let refused = contained("a.svg", || {
        inside = in_contained_svg_step();
        panic!("stopped");
    });
    assert!(matches!(
        refused,
        Err::<(), _>(ImageError::InvalidSvg { .. })
    ));
    assert!(inside && !in_contained_svg_step());
}

#[test]
fn a_step_that_ends_gives_its_result() {
    assert_eq!(contained("a.svg", || 7).unwrap(), 7);
    assert!(!in_contained_svg_step());
}

#[test]
fn every_route_refuses_a_drawing_that_stops_the_reader() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("a.svg");
    std::fs::write(
        &path,
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="4" height="4"/>"#,
    )
    .unwrap();
    let routes: [&dyn Fn() -> Option<ImageError>; 3] = [
        &|| crate::svg::header_path(&path).err(),
        &|| crate::decode_svg_cancellable(&path, || false).err(),
        &|| crate::svg_picture(&path, &|| false).err(),
    ];
    for route in routes {
        assert!(route().is_none());
        for step in 0..2 {
            STEPS_LEFT.set(step);
            assert!(matches!(route(), Some(ImageError::InvalidSvg { .. })));
        }
        STEPS_LEFT.set(u32::MAX);
    }
}
