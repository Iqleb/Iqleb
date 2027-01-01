use iqleb_core::rich_content::{ObjectContent, RgbColor, Run, SlideObject};

use super::support::{deck, objects, pdf, pdf_with_objects, text_of, Page, LETTER};

fn font(name: &str, extra: &str) -> String {
    format!(
        "/Font << /F1 << /Type /Font /Subtype /Type1 /BaseFont /{name} /Encoding /WinAnsiEncoding {extra} >> >>"
    )
}

fn runs(object: &SlideObject) -> &[Run] {
    let ObjectContent::Shape(shape) = &object.content else {
        panic!("expected a text box")
    };
    &shape.text.as_ref().expect("text").paragraphs[0]
        .paragraph
        .runs
}

fn first_run_of(content: &str, resources: &str) -> Run {
    let directory = tempfile::tempdir().unwrap();
    let bytes = pdf(LETTER, &[Page::Resourced(content, resources)]);
    let (presentation, _, _) = deck(directory.path(), &bytes);
    runs(objects(&presentation, 0)[0])[0].clone()
}

fn colour_of(content: &str) -> Option<RgbColor> {
    first_run_of(
        &format!("BT /F1 12 Tf 72 700 Td {content} (x) Tj ET"),
        &font("Helvetica", ""),
    )
    .style
    .color
}

fn rgb(red: u8, green: u8, blue: u8) -> Option<RgbColor> {
    Some(RgbColor { red, green, blue })
}

#[test]
fn a_font_name_loses_its_subset_prefix_and_style_suffix_and_keeps_the_family() {
    let run = first_run_of(
        "BT /F1 12 Tf 72 700 Td (Revenue) Tj ET",
        &font("ABCDEF+Calibri-Bold", ""),
    );
    assert_eq!(run.style.font_family.as_deref(), Some("Calibri"));
    assert!(run.style.bold);
    assert!(!run.style.italic);
}

#[test]
fn a_camel_case_family_gets_spaces_and_a_trailing_mt_is_dropped() {
    let run = first_run_of(
        "BT /F1 12 Tf 72 700 Td (Revenue) Tj ET",
        &font("TimesNewRomanPS-ItalicMT", ""),
    );
    assert_eq!(run.style.font_family.as_deref(), Some("Times New Roman"));
    assert!(run.style.italic);
    let run = first_run_of(
        "BT /F1 12 Tf 72 700 Td (Revenue) Tj ET",
        &font("ArialMT", ""),
    );
    assert_eq!(run.style.font_family.as_deref(), Some("Arial"));
}

#[test]
fn descriptor_flags_make_a_plain_name_bold_and_italic() {
    let descriptor = "/FontDescriptor << /Type /FontDescriptor /FontName /Plain /Flags 262240 >>";
    let run = first_run_of(
        "BT /F1 12 Tf 72 700 Td (Revenue) Tj ET",
        &font("Plain", descriptor),
    );
    assert_eq!(run.style.font_family.as_deref(), Some("Plain"));
    assert!(run.style.bold);
    assert!(run.style.italic);
}

#[test]
fn an_oblique_name_is_italic() {
    let run = first_run_of(
        "BT /F1 12 Tf 72 700 Td (Revenue) Tj ET",
        &font("Helvetica-BoldOblique", ""),
    );
    assert!(run.style.bold);
    assert!(run.style.italic);
}

#[test]
fn the_fill_colour_operators_become_rgb_hex() {
    assert_eq!(colour_of(""), rgb(0, 0, 0));
    assert_eq!(colour_of("1 0 0 rg"), rgb(255, 0, 0));
    assert_eq!(colour_of("0.5 g"), rgb(128, 128, 128));
    assert_eq!(colour_of("1 0 0 0 k"), rgb(0, 255, 255));
    assert_eq!(colour_of("0 0 0 1 k"), rgb(0, 0, 0));
    assert_eq!(colour_of("0 0 0 0 k"), rgb(255, 255, 255));
    assert_eq!(colour_of("0.2 0.4 0.6 rg"), rgb(51, 102, 153));
    assert_eq!(colour_of("2 -1 0.5 rg"), rgb(255, 0, 128));
}

#[test]
fn sc_and_scn_follow_the_colour_space_set_by_cs() {
    assert_eq!(colour_of("/DeviceRGB cs 0 0 1 sc"), rgb(0, 0, 255));
    assert_eq!(colour_of("/DeviceGray cs 0.25 scn"), rgb(64, 64, 64));
    assert_eq!(colour_of("/DeviceCMYK cs 0 1 0 0 scn"), rgb(255, 0, 255));
}

#[test]
fn an_icc_based_space_maps_by_its_component_count() {
    let directory = tempfile::tempdir().unwrap();
    let resources = format!(
        "{} /ColorSpace << /CS3 [/ICCBased 6 0 R] /CS4 [/ICCBased 7 0 R] >>",
        font("Helvetica", "")
    );
    let icc = |components: u8| format!("<< /N {components} /Length 0 >>\nstream\n\nendstream");
    let (three, four) = (icc(3), icc(4));
    for (content, expected) in [
        ("/CS3 cs 1 0 0 sc", rgb(255, 0, 0)),
        ("/CS4 cs 1 0 0 0 scn", rgb(0, 255, 255)),
    ] {
        let page = format!("BT /F1 12 Tf 72 700 Td {content} (x) Tj ET");
        let bytes = pdf_with_objects(
            LETTER,
            &[Page::Resourced(&page, &resources)],
            &[&three, &four],
        );
        let (presentation, _, _) = deck(directory.path(), &bytes);
        assert_eq!(runs(objects(&presentation, 0)[0])[0].style.color, expected);
    }
}

#[test]
fn a_colour_space_that_is_not_device_or_icc_leaves_the_colour_unset() {
    assert_eq!(colour_of("/Pattern cs /P1 scn"), None);
    assert_eq!(colour_of("/Separation1 cs 1 scn"), None);
}

#[test]
fn absurd_colour_operand_counts_leave_the_colour_unset_and_the_text_intact() {
    let many = "1 ".repeat(60);
    assert_eq!(colour_of(&format!("{many} rg")), None);
    assert_eq!(colour_of(&format!("{many} scn")), None);
    assert_eq!(colour_of("1 0 rg"), None);
    assert_eq!(colour_of("(a) rg"), None);
}

#[test]
fn colour_operators_without_operands_leave_the_colour_unset() {
    assert_eq!(colour_of("rg"), None);
    assert_eq!(colour_of("/Pattern cs scn"), None);
    assert_eq!(colour_of("/DeviceRGB cs sc"), None);
}

#[test]
fn graphics_state_restore_brings_the_colour_back() {
    let directory = tempfile::tempdir().unwrap();
    let content = "1 0 0 rg q 0 0 1 rg BT /F1 12 Tf 72 700 Td (blue) Tj ET Q BT /F1 12 Tf 72 680 Td (red) Tj ET";
    let bytes = pdf(LETTER, &[Page::Resourced(content, &font("Helvetica", ""))]);
    let (presentation, _, _) = deck(directory.path(), &bytes);
    let boxes = objects(&presentation, 0);
    assert_eq!(runs(boxes[0])[0].style.color, rgb(0, 0, 255));
    assert_eq!(runs(boxes[1])[0].style.color, rgb(255, 0, 0));
}

#[test]
fn a_line_that_changes_face_keeps_one_box_with_one_run_per_face() {
    let directory = tempfile::tempdir().unwrap();
    let resources = "/Font << /F1 << /Type /Font /Subtype /Type1 /BaseFont /Helvetica >> /F2 << /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold >> >>";
    let content = "BT /F1 12 Tf 72 700 Td (Hello ) Tj /F2 12 Tf 1 0 0 rg (world) Tj ET";
    let bytes = pdf(LETTER, &[Page::Resourced(content, resources)]);
    let (presentation, _, _) = deck(directory.path(), &bytes);
    let boxes = objects(&presentation, 0);
    assert_eq!(boxes.len(), 1);
    assert_eq!(text_of(boxes[0]).as_deref(), Some("Hello world"));
    let runs = runs(boxes[0]);
    assert_eq!(runs.len(), 2);
    assert_eq!(runs[0].text, "Hello ");
    assert!(!runs[0].style.bold);
    assert_eq!(runs[0].style.color, rgb(0, 0, 0));
    assert_eq!(runs[1].text, "world");
    assert!(runs[1].style.bold);
    assert_eq!(runs[1].style.color, rgb(255, 0, 0));
}

#[test]
fn a_hostile_font_name_is_sanitised_and_length_bounded_before_the_package() {
    let long = "A".repeat(500);
    let run = first_run_of(
        "BT /F1 12 Tf 72 700 Td (x) Tj ET",
        &font(&format!("{long}-Bold"), ""),
    );
    let family = run.style.font_family.expect("a family");
    assert_eq!(family.chars().count(), 64);
    let run = first_run_of(
        "BT /F1 12 Tf 72 700 Td (x) Tj ET",
        &font("Evil#22#3E#3Cscript#3E#00#0AName#2D#42old", ""),
    );
    let family = run.style.font_family.expect("a family");
    assert!(
        family
            .chars()
            .all(|c| c.is_alphanumeric() || c == ' ' || c == '.' || c == '_'),
        "{family:?}"
    );
    assert!(family.contains("Evil"), "{family:?}");
    assert!(run.style.bold);
    let run = first_run_of(
        "BT /F1 12 Tf 72 700 Td (x) Tj ET",
        &font("#3C#3E#22#00", ""),
    );
    assert_eq!(run.style.font_family, None);
}
