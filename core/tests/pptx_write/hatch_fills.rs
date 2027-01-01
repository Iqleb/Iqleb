use iqleb_core::rich_content::{
    HatchFill, Presentation, PresetGeometry, RgbColor, ShapeFill, ShapeGeometry,
};

use super::support::{only_shape, read, shape_deck, slide_xml, written};

const RED: RgbColor = RgbColor {
    red: 255,
    green: 0,
    blue: 0,
};

fn deck(fill: ShapeFill) -> Presentation {
    shape_deck(ShapeGeometry::Preset(PresetGeometry::Rectangle), fill, None)
}

fn hatch(angle_tenths: u16, crossed: bool, background: Option<RgbColor>) -> ShapeFill {
    ShapeFill::Hatch(HatchFill {
        color: RED,
        background,
        angle_tenths,
        spacing_emu: 76_200,
        crossed,
    })
}

fn preset(fill: ShapeFill) -> String {
    let xml = slide_xml(&deck(fill));
    let start = xml.find("<a:pattFill prst=\"").expect("pattFill") + 18;
    xml[start..xml[start..].find('"').unwrap() + start].to_owned()
}

#[test]
fn angles_and_crossing_map_to_pattern_presets() {
    assert_eq!(preset(hatch(0, false, None)), "ltHorz");
    assert_eq!(preset(hatch(450, false, None)), "ltUpDiag");
    assert_eq!(preset(hatch(900, false, None)), "ltVert");
    assert_eq!(preset(hatch(1350, false, None)), "ltDnDiag");
    assert_eq!(preset(hatch(1790, false, None)), "ltHorz");
    assert_eq!(preset(hatch(0, true, None)), "cross");
    assert_eq!(preset(hatch(450, true, None)), "diagCross");
}

#[test]
fn a_written_hatch_reads_back_with_its_angle_colours_and_crossing() {
    for (angle, crossed, background) in [
        (0, false, None),
        (
            450,
            false,
            Some(RgbColor {
                red: 0,
                green: 0,
                blue: 255,
            }),
        ),
        (900, false, None),
        (1350, false, None),
        (0, true, None),
        (450, true, None),
    ] {
        let (_directory, path, _bytes) = written(&deck(hatch(angle, crossed, background)));
        let back = read(&path);
        let shape = only_shape(&back);
        let ShapeFill::Hatch(read) = &shape.fill else {
            panic!("hatch, got {:?}", shape.fill)
        };
        assert_eq!(
            (read.angle_tenths, read.crossed, read.color, read.background),
            (angle, crossed, RED, background)
        );
    }
}

#[test]
fn a_crossed_hatch_at_a_right_angle_is_a_plain_cross() {
    assert_eq!(preset(hatch(900, true, None)), "cross");
}

#[test]
fn a_hatch_and_a_text_rotation_at_the_range_edge_validate_only_inside_it() {
    assert!(deck(hatch(1799, false, None)).validate().is_ok());
    assert!(deck(hatch(1800, false, None)).validate().is_err());
}
