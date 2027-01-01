use iqleb_core::rich_content::{Presentation, PresetGeometry, ShapeFill, ShapeGeometry, TextBody};

use super::support::{only_shape, read, shape_deck, slide_xml, written};

fn deck(rotation_60000ths: u32) -> Presentation {
    let text = TextBody {
        rotation_60000ths,
        ..TextBody::default()
    };
    shape_deck(
        ShapeGeometry::Preset(PresetGeometry::Rectangle),
        ShapeFill::None,
        Some(text),
    )
}

#[test]
fn a_text_rotation_is_written_on_the_body_properties() {
    assert!(slide_xml(&deck(5_400_000)).contains(" rot=\"5400000\""));
    assert!(!slide_xml(&deck(0)).contains(" rot="));
}

#[test]
fn a_written_text_rotation_reads_back() {
    for rotation in [0, 1, 5_400_000, 21_599_999] {
        let (_directory, path, _bytes) = written(&deck(rotation));
        let back = read(&path);
        let shape = only_shape(&back);
        assert_eq!(
            shape.text.as_ref().expect("text").rotation_60000ths,
            rotation
        );
    }
}

#[test]
fn a_text_rotation_validates_only_below_a_full_turn() {
    assert!(deck(21_599_999).validate().is_ok());
    assert!(deck(21_600_000).validate().is_err());
}
