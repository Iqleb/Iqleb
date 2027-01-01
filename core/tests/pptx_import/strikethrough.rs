use iqleb_core::rich_content::{read_pptx, write_pptx, ObjectContent, Presentation};
use iqleb_core::slide_render::{Op, Segment};

use super::support::{deck_with_slide, named, read_parts, scene_of, text_shape, write};

const FRAME: (f32, f32, f32, f32) = (100.0, 50.0, 400.0, 300.0);

fn deck(paragraphs: &str) -> Presentation {
    read_parts(&deck_with_slide("", &text_shape(10, FRAME, "", paragraphs)))
}

fn run(properties: &str, text: &str) -> String {
    format!(r#"<a:r><a:rPr sz="2000" {properties}/><a:t>{text}</a:t></a:r>"#)
}

fn struck(presentation: &Presentation) -> Vec<bool> {
    let ObjectContent::Shape(shape) = &named(presentation, 0, "Box 10").content else {
        panic!("not a shape");
    };
    let text = shape.text.as_ref().expect("text");
    text.paragraphs
        .iter()
        .flat_map(|paragraph| &paragraph.paragraph.runs)
        .map(|run| run.style.strikethrough)
        .collect()
}

fn rules(presentation: &Presentation) -> Vec<(f32, f32, f32, f32)> {
    scene_of(presentation).pages[0]
        .ops
        .iter()
        .filter_map(|op| match op {
            Op::Path(path) if path.stroke.is_none() => {
                let points: Vec<(f32, f32)> = path
                    .segments
                    .iter()
                    .filter_map(|segment| match segment {
                        Segment::Move(x, y) | Segment::Line(x, y) => Some((*x, *y)),
                        _ => None,
                    })
                    .collect();
                let xs = points.iter().map(|point| point.0);
                let ys = points.iter().map(|point| point.1);
                Some((
                    xs.clone().fold(f32::MAX, f32::min),
                    xs.fold(f32::MIN, f32::max),
                    ys.clone().fold(f32::MAX, f32::min),
                    ys.fold(f32::MIN, f32::max),
                ))
            }
            _ => None,
        })
        .collect()
}

fn baseline(presentation: &Presentation) -> f32 {
    scene_of(presentation).pages[0]
        .ops
        .iter()
        .find_map(|op| match op {
            Op::Text(text) => Some(text.matrix.f),
            _ => None,
        })
        .expect("text")
}

#[test]
fn single_and_double_strike_are_read_and_no_strike_overrides_an_inherited_one() {
    let paragraphs = format!(
        r#"<a:p><a:pPr><a:defRPr strike="sngStrike"/></a:pPr>{}{}{}{}</a:p>"#,
        run(r#"strike="sngStrike""#, "a"),
        run(r#"strike="dblStrike""#, "b"),
        run(r#"strike="noStrike""#, "c"),
        run("", "d"),
    );
    assert_eq!(struck(&deck(&paragraphs)), [true, true, false, true]);
}

#[test]
fn a_struck_run_has_a_line_through_its_letters() {
    let plain = deck(&format!("<a:p>{}</a:p>", run("", "$999")));
    assert!(rules(&plain).is_empty());
    let struck = deck(&format!(
        "<a:p>{}</a:p>",
        run(r#"strike="sngStrike""#, "$999")
    ));
    let lines = rules(&struck);
    assert_eq!(lines.len(), 1, "{lines:?}");
    let (left, right, top, bottom) = lines[0];
    assert!(right - left > 30.0, "{lines:?}");
    let base = baseline(&struck);
    assert!(top > base - 7.0 && bottom < base - 3.0, "{lines:?} {base}");
}

#[test]
fn a_bullet_before_struck_text_is_not_struck() {
    let paragraph = format!(
        r#"<a:p><a:pPr marL="342900" indent="-342900"><a:buChar char="-"/></a:pPr>{}</a:p>"#,
        run(r#"strike="sngStrike""#, "gone")
    );
    assert_eq!(rules(&deck(&paragraph)).len(), 1);
}

#[test]
fn a_written_deck_keeps_the_strikethrough() {
    let paragraphs = format!(
        "<a:p>{}{}</a:p>",
        run(r#"strike="sngStrike""#, "old"),
        run("", "new")
    );
    let directory = tempfile::tempdir().expect("tempdir");
    let source = write(
        directory.path(),
        "in.pptx",
        &deck_with_slide("", &text_shape(10, FRAME, "", &paragraphs)),
    );
    let out = directory.path().join("out.pptx");
    write_pptx(&read_pptx(&source).expect("read").presentation, &out).expect("write");
    assert_eq!(
        struck(&read_pptx(&out).expect("read back").presentation),
        [true, false]
    );
}
