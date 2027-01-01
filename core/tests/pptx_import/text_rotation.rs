use iqleb_core::rich_content::ObjectContent;

use super::support::{deck_with_slide, objects, paragraph_xml, read_parts, text_shape};

fn rotation(attribute: &str) -> u32 {
    let shape = text_shape(
        10,
        (50.0, 50.0, 200.0, 50.0),
        attribute,
        &paragraph_xml(">", "turned"),
    );
    let deck = read_parts(&deck_with_slide("", &shape));
    match &objects(&deck, 0)[0].content {
        ObjectContent::Shape(shape) => shape.text.as_ref().expect("text").rotation_60000ths,
        other => panic!("not a shape: {other:?}"),
    }
}

#[test]
fn body_rotation_is_read_and_wrapped_into_one_turn() {
    assert_eq!(rotation(""), 0);
    assert_eq!(rotation("rot=\"5400000\""), 5_400_000);
    assert_eq!(rotation("rot=\"21600000\""), 0);
    assert_eq!(rotation("rot=\"-5400000\""), 16_200_000);
    assert_eq!(rotation("rot=\"172800000\""), 0);
}
