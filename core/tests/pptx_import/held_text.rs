use iqleb_core::rich_content::read_pptx;

use super::support::{
    deck_with_slide, objects, paragraphs, read_parts, refusal, set, text_of, text_shape, write,
    Parts,
};

const FRAME: (f32, f32, f32, f32) = (50.0, 50.0, 400.0, 130.0);
const FLOOR: u64 = 64 * 1024 * 1024;

fn styled(runs: usize, length: usize) -> Parts {
    let name = "A".repeat(length);
    let paragraph = format!("<a:p>{}</a:p>", "<a:r><a:t>x</a:t></a:r>".repeat(runs));
    let shape = text_shape(10, FRAME, "", &paragraph).replacen(
        "<a:lstStyle/>",
        &format!(
            r#"<a:lstStyle><a:lvl1pPr><a:defRPr><a:latin typeface="{name}"/></a:defRPr></a:lvl1pPr></a:lstStyle>"#
        ),
        1,
    );
    deck_with_slide("", &shape)
}

fn held(parts: &Parts) -> u64 {
    let directory = tempfile::tempdir().expect("tempdir");
    let path = write(directory.path(), "built.pptx", parts);
    match read_pptx(&path) {
        Ok(report) => paragraphs(objects(&report.presentation, 0)[0])
            .iter()
            .flat_map(|paragraph| &paragraph.paragraph.runs)
            .filter_map(|run| run.style.font_family.as_ref())
            .map(|name| name.len() as u64)
            .sum(),
        Err(error) => {
            assert_eq!(error.kind(), "limit-exceeded", "{error}");
            assert!(error.to_string().contains("styled text"), "{error}");
            0
        }
    }
}

#[test]
fn text_held_from_styles_grows_with_the_input() {
    let (small, large) = (held(&styled(1_000, 2_048)), held(&styled(8_000, 16_384)));
    assert!(small > 0);
    assert!(large <= 8 * small + FLOOR, "{small} then {large}");
}

#[test]
fn styled_text_within_the_bound_is_copied_to_every_run() {
    let deck = read_parts(&styled(400, 200));
    let runs = &paragraphs(objects(&deck, 0)[0])[0].paragraph.runs;
    assert_eq!(runs.len(), 400);
    assert!(runs
        .iter()
        .all(|run| run.style.font_family.as_deref() == Some("A".repeat(200).as_str())));
}

#[test]
fn repeated_style_text_counts_toward_the_bound() {
    let marker = "A".repeat(16_384);
    let shape = text_shape(10, FRAME, "", &"<a:p/>".repeat(4_000)).replacen(
        "<a:lstStyle/>",
        &format!(r#"<a:lstStyle><a:lvl1pPr><a:buChar char="{marker}"/></a:lvl1pPr></a:lstStyle>"#),
        1,
    );
    let (kind, message) = refusal(&deck_with_slide("", &shape), "deck.pptx");
    assert_eq!(kind, "limit-exceeded");
    assert!(message.contains("styled text"), "{message}");
}

#[test]
fn repeated_relationship_text_counts_toward_the_bound() {
    let run = r#"<a:r><a:rPr><a:hlinkClick r:id="rLong"/></a:rPr><a:t>x</a:t></a:r>"#;
    let paragraph = format!("<a:p>{}</a:p>", run.repeat(40_000));
    let mut deck = deck_with_slide("", &text_shape(10, FRAME, "", &paragraph));
    let name = "ppt/slides/_rels/slide1.xml.rels";
    let target = format!("https://example.invalid/{}", "a".repeat(2_000));
    let relationships = text_of(&deck, name).replacen(
        "</Relationships>",
        &format!(
            r#"<Relationship Id="rLong" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="{target}" TargetMode="External"/></Relationships>"#
        ),
        1,
    );
    set(&mut deck, name, relationships);
    let (kind, message) = refusal(&deck, "deck.pptx");
    assert_eq!(kind, "limit-exceeded");
    assert!(message.contains("styled text"), "{message}");
}
