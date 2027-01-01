use iqleb_core::rich_content::{CanvasRect, ObjectFrame};

use super::support::*;

fn shape(rotation: i32) -> String {
    format!(
        r#"<p:sp><p:nvSpPr><p:cNvPr id="3" name="child"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm rot="{rotation}"><a:off x="1000" y="1000"/><a:ext cx="500" cy="200"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr></p:sp>"#
    )
}

fn group(name: &str, turn: &str, children: &str) -> String {
    format!(
        r#"<p:grpSp><p:nvGrpSpPr><p:cNvPr id="2" name="{name}"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm {turn}><a:off x="1000" y="1000"/><a:ext cx="2000" cy="1000"/><a:chOff x="1000" y="1000"/><a:chExt cx="2000" cy="1000"/></a:xfrm></p:grpSpPr>{children}</p:grpSp>"#
    )
}

fn child_frame(shapes: &str) -> ObjectFrame {
    named(&read_parts(&deck_with_slide("", shapes)), 0, "child").frame
}

fn frame(x_emu: i64, y_emu: i64, rotation: i32, flips: (bool, bool)) -> ObjectFrame {
    ObjectFrame {
        bounds: Some(CanvasRect {
            x_emu,
            y_emu,
            width_emu: 500,
            height_emu: 200,
        }),
        rotation_60000ths: rotation,
        flip_horizontal: flips.0,
        flip_vertical: flips.1,
    }
}

#[test]
fn a_turned_group_turns_its_children_about_its_centre() {
    let child = child_frame(&group("g", r#"rot="5400000""#, &shape(0)));
    assert_eq!(child, frame(2150, 650, 5_400_000, (false, false)));
}

#[test]
fn a_flipped_group_mirrors_its_children() {
    let horizontal = child_frame(&group("g", r#"flipH="1""#, &shape(0)));
    assert_eq!(horizontal, frame(2500, 1000, 0, (true, false)));
    let vertical = child_frame(&group("g", r#"flipV="1""#, &shape(0)));
    assert_eq!(vertical, frame(1000, 1800, 0, (false, true)));
}

#[test]
fn a_mirrored_group_reverses_the_turn_of_a_child() {
    let child = child_frame(&group("g", r#"flipH="1""#, &shape(1_800_000)));
    assert_eq!(child, frame(2500, 1000, 19_800_000, (true, false)));
    let both = child_frame(&group("g", r#"flipH="1" flipV="1""#, &shape(1_800_000)));
    assert_eq!(both, frame(2500, 1800, 12_600_000, (false, false)));
}

#[test]
fn nested_groups_compose_from_the_inside_out() {
    let inner = group("inner", r#"flipH="1""#, &shape(0));
    let child = child_frame(&group("outer", r#"rot="5400000""#, &inner));
    assert_eq!(child, frame(2150, 2150, 5_400_000, (true, false)));
}

#[test]
fn the_group_itself_keeps_no_turn_that_its_children_already_carry() {
    let presentation = read_parts(&deck_with_slide(
        "",
        &group("g", r#"rot="5400000" flipH="1" flipV="1""#, &shape(0)),
    ));
    let frame = named(&presentation, 0, "g").frame;
    assert_eq!(
        (
            frame.rotation_60000ths,
            frame.flip_horizontal,
            frame.flip_vertical
        ),
        (0, false, false)
    );
}

fn sized(x_emu: i64, y_emu: i64, width_emu: i64, height_emu: i64, rotation: i32) -> ObjectFrame {
    ObjectFrame {
        bounds: Some(CanvasRect {
            x_emu,
            y_emu,
            width_emu,
            height_emu,
        }),
        rotation_60000ths: rotation,
        ..ObjectFrame::default()
    }
}

fn boxed(
    turn: &str,
    ext: (i64, i64),
    child_off: i64,
    child_ext: (i64, i64),
    inner: &str,
) -> String {
    format!(
        r#"<p:grpSp><p:nvGrpSpPr><p:cNvPr id="2" name="g"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm {turn}><a:off x="0" y="0"/><a:ext cx="{}" cy="{}"/><a:chOff x="{child_off}" y="{child_off}"/><a:chExt cx="{}" cy="{}"/></a:xfrm></p:grpSpPr>{inner}</p:grpSp>"#,
        ext.0, ext.1, child_ext.0, child_ext.1
    )
}

fn centred(rotation: i32) -> String {
    format!(
        r#"<p:sp><p:nvSpPr><p:cNvPr id="3" name="child"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm rot="{rotation}"><a:off x="500" y="800"/><a:ext cx="1000" cy="400"/></a:xfrm></p:spPr></p:sp>"#
    )
}

fn stretched(inner: &str) -> ObjectFrame {
    child_frame(&boxed("", (6000, 2000), 0, (2000, 2000), inner))
}

#[test]
fn a_child_turned_towards_upright_is_scaled_on_its_swapped_sides() {
    assert_eq!(
        stretched(&centred(-5_400_000)),
        sized(2500, 400, 1000, 1200, 16_200_000)
    );
    for rotation in [2_700_000, 5_400_000, 13_500_000, 16_200_000] {
        assert_eq!(
            stretched(&centred(rotation)),
            sized(2500, 400, 1000, 1200, rotation)
        );
    }
    for rotation in [0, 2_699_999, 8_100_000, 10_800_000, 18_900_000] {
        assert_eq!(
            stretched(&centred(rotation)),
            sized(1500, 800, 3000, 400, rotation)
        );
    }
}

#[test]
fn a_turn_from_an_inner_group_swaps_the_sides_an_outer_group_scales() {
    let inner = format!(
        r#"<p:grpSp><p:nvGrpSpPr><p:cNvPr id="4" name="inner"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm rot="5400000"><a:off x="500" y="500"/><a:ext cx="1000" cy="1000"/></a:xfrm></p:grpSpPr>{}</p:grpSp>"#,
        centred(0)
    );
    assert_eq!(stretched(&inner), sized(2500, 400, 1000, 1200, 5_400_000));
}

#[test]
fn a_group_turns_about_the_centre_of_its_own_box() {
    let child = child_frame(&boxed(
        r#"rot="5400000""#,
        (4000, 2000),
        1000,
        (2000, 1000),
        &shape(0),
    ));
    assert_eq!(child, sized(2300, -700, 1000, 400, 5_400_000));
}
