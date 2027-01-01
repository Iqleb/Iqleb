use super::*;
use harfrust::{Buffer, ShapeOptions, ShaperFont};

const SAMPLES: [(&str, Direction); 12] = [
    ("office AVATAR 1/2", Direction::LeftToRight),
    ("e\u{301}lan \u{202E}x", Direction::LeftToRight),
    ("office AVATAR", Direction::RightToLeft),
    ("Ωμέγα", Direction::LeftToRight),
    ("привет", Direction::LeftToRight),
    ("123 (4.5) %", Direction::LeftToRight),
    ("123 (4.5) %", Direction::RightToLeft),
    ("مرحبا لا", Direction::RightToLeft),
    ("مرحبا لا", Direction::LeftToRight),
    ("שָׁלוֹם", Direction::RightToLeft),
    ("नमस्ते क्षि", Direction::LeftToRight),
    ("한국 ไทย", Direction::LeftToRight),
];

fn shaped(face: &Face, text: &str, direction: Direction, kept: bool) -> Vec<[i32; 5]> {
    let mut buffer = Buffer::new();
    buffer.push_str(text);
    buffer.set_direction(direction);
    buffer.guess_segment_properties();
    let plan = kept.then(|| face.plan(buffer.direction(), buffer.script()));
    let options = ShapeOptions::new().plan(plan.as_deref());
    harfrust::shape(&ShaperFont::new(&face.font), &mut buffer, options).unwrap();
    buffer
        .glyph_infos()
        .iter()
        .zip(buffer.glyph_positions())
        .map(|(info, position)| {
            [
                info.glyph_id as i32,
                info.cluster as i32,
                position.x_advance,
                position.x_offset,
                position.y_offset,
            ]
        })
        .collect()
}

#[test]
fn a_kept_plan_shapes_like_a_new_one_in_every_face() {
    for face in faces() {
        for _ in 0..2 {
            for (text, direction) in SAMPLES {
                assert_eq!(
                    shaped(face, text, direction, true),
                    shaped(face, text, direction, false),
                    "{} {text:?} {direction:?}",
                    face.name
                );
            }
        }
    }
}

#[test]
fn one_plan_is_kept_for_each_script_and_direction() {
    let face = &faces()[0];
    let first = face.plan(Direction::LeftToRight, Some(Script::LATIN));
    let others = [
        face.plan(Direction::RightToLeft, Some(Script::LATIN)),
        face.plan(Direction::LeftToRight, Some(Script::GREEK)),
        face.plan(Direction::LeftToRight, None),
        faces()[1].plan(Direction::LeftToRight, Some(Script::LATIN)),
    ];
    assert!(others.iter().all(|plan| !Arc::ptr_eq(plan, &first)));
    let again = face.plan(Direction::LeftToRight, Some(Script::LATIN));
    assert!(Arc::ptr_eq(&again, &first));
}
