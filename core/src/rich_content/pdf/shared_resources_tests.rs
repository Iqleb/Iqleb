use super::fonts::FONT_ENTRY_PARSES;
use super::parse_pdf;
use super::structure::CATEGORY_BUILDS;
use super::test_support::*;
use crate::document_security::{ProcessingLimits, SafetyCode, WorkControl};

const ZAPF: &str = "<< /Type /Font /Subtype /Type1 /BaseFont /ZapfDingbats >>";
const DIFFERENCES: &str = "<< /Type /Font /Subtype /Type1 /BaseFont /Courier /Encoding << /Type /Encoding /Differences [97 /x] >> >>";

fn document(pages_extra: &str, pages: &[(&str, &str)], objects: &[(u32, &str)]) -> Vec<u8> {
    let kids = (0..pages.len())
        .map(|index| format!("{} 0 R", 10 + index))
        .collect::<Vec<_>>()
        .join(" ");
    let mut data = b"%PDF-1.4\n".to_vec();
    let mut push = |number: u32, body: &str| {
        data.extend_from_slice(format!("{number} 0 obj\n{body}\nendobj\n").as_bytes());
    };
    push(1, "<< /Type /Catalog /Pages 2 0 R >>");
    push(
        2,
        &format!(
            "<< /Type /Pages /Kids [{kids}] /Count {} {pages_extra} >>",
            pages.len()
        ),
    );
    for (index, (attributes, content)) in pages.iter().enumerate() {
        let page = 10 + index as u32;
        let stream = 1_000 + index as u32;
        push(
            page,
            &format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] {attributes} /Contents {stream} 0 R >>"),
        );
        push(stream, &stream_object(content));
    }
    for (number, body) in objects {
        push(*number, body);
    }
    data.extend_from_slice(b"trailer\n<< /Size 3000 /Root 1 0 R >>\nstartxref\n0\n%%EOF\n");
    data
}

fn font_names(entries: usize) -> String {
    (0..entries)
        .map(|index| format!("/F{index} 5 0 R"))
        .collect::<Vec<_>>()
        .join(" ")
}

fn shared_pages(pages: usize, entries: usize) -> Vec<u8> {
    let names = font_names(entries);
    let resources = format!("<< /Font << {names} >> >>");
    let content = "BT /F1 12 Tf 72 700 Td (x) Tj ET";
    let page = vec![("/Resources 3 0 R", content); pages];
    document("", &page, &[(3, &resources), (5, HELVETICA_WIN_ANSI)])
}

fn font_parses(data: &[u8]) -> usize {
    FONT_ENTRY_PARSES.set(0);
    assert!(converts(data).contains('x'));
    FONT_ENTRY_PARSES.get()
}

#[test]
fn a_resources_dictionary_shared_by_every_page_is_read_once() {
    let few = font_parses(&shared_pages(16, 2_000));
    let many = font_parses(&shared_pages(128, 2_000));
    assert_eq!(few, many);
    assert!(many <= 3, "{few} {many}");
}

#[test]
fn a_small_shared_inline_dictionary_is_read_once_too() {
    assert_eq!(
        font_parses(&shared_pages(16, 100)),
        font_parses(&shared_pages(128, 100))
    );
    assert!(font_parses(&shared_pages(128, 100)) <= 3);
}

#[test]
fn the_same_font_name_in_different_resources_objects_keeps_each_font() {
    let data = document(
        "",
        &[
            ("/Resources 3 0 R", "BT /F1 12 Tf 72 700 Td (\\351) Tj ET"),
            ("/Resources 4 0 R", "BT /F1 12 Tf 72 700 Td (a) Tj ET"),
            ("/Resources 3 0 R", "BT /F1 12 Tf 72 700 Td (\\351) Tj ET"),
        ],
        &[
            (3, "<< /Font << /F1 5 0 R >> >>"),
            (4, "<< /Font << /F1 6 0 R >> >>"),
            (5, HELVETICA_WIN_ANSI),
            (6, ZAPF),
        ],
    );
    assert_eq!(converts(&data).matches('\u{e9}').count(), 2);
    assert!(converts(&data).contains('\u{2741}'));
}

#[test]
fn inline_resources_inherited_resources_and_indirect_font_dictionaries_resolve() {
    let data = document(
        "/Resources << /Font << /F1 5 0 R >> >>",
        &[
            ("", "BT /F1 12 Tf 72 700 Td (\\351) Tj ET"),
            (
                "/Resources << /Font << /F1 6 0 R >> >>",
                "BT /F1 12 Tf 72 700 Td (a) Tj ET",
            ),
            (
                "/Resources << /Font 7 0 R >>",
                "BT /F2 12 Tf 72 700 Td (\\351) Tj ET",
            ),
        ],
        &[(5, HELVETICA_WIN_ANSI), (6, ZAPF), (7, "<< /F2 5 0 R >>")],
    );
    let text = converts(&data);
    assert_eq!(text.matches('\u{e9}').count(), 2, "{text}");
    assert!(text.contains('\u{2741}'), "{text}");
}

#[test]
fn a_form_with_its_own_font_resources_does_not_reuse_the_page_font() {
    let data = document(
        "",
        &[(
            "/Resources << /Font << /F1 5 0 R >> /XObject << /X1 8 0 R >> >>",
            "BT /F1 12 Tf 72 700 Td (\\351) Tj ET /X1 Do",
        )],
        &[
            (5, HELVETICA_WIN_ANSI),
            (6, ZAPF),
            (
                8,
                "<< /Type /XObject /Subtype /Form /BBox [0 0 612 792] /Resources << /Font << /F1 6 0 R >> >> /Length 33 >>\nstream\nBT /F1 12 Tf 72 600 Td (a) Tj ET\nendstream",
            ),
        ],
    );
    let text = converts(&data);
    assert!(
        text.contains('\u{e9}') && text.contains('\u{2741}'),
        "{text}"
    );
}

#[test]
fn an_undecoded_font_in_a_later_resources_object_still_refuses() {
    let data = document(
        "",
        &[
            ("/Resources 3 0 R", "BT /F1 12 Tf 72 700 Td (x) Tj ET"),
            ("/Resources 3 0 R", "BT /F1 12 Tf 72 700 Td (x) Tj ET"),
            ("/Resources 4 0 R", "BT /F1 12 Tf 72 700 Td (a) Tj ET"),
        ],
        &[
            (3, "<< /Font << /F1 5 0 R >> >>"),
            (4, "<< /Font << /F1 6 0 R >> >>"),
            (5, HELVETICA_WIN_ANSI),
            (6, DIFFERENCES),
        ],
    );
    assert!(refusal(&data).contains("Courier"));
}

fn other_category_pdf(pages: usize, entries: usize, category: &str, content: &str) -> Vec<u8> {
    let names = (0..entries)
        .map(|index| format!("/N{index} 4 0 R"))
        .collect::<Vec<_>>()
        .join(" ");
    let resources = format!("<< /Font << /F1 5 0 R >> /{category} << {names} >> >>");
    let page = vec![("/Resources 3 0 R", content); pages];
    document(
        "",
        &page,
        &[
            (3, &resources),
            (4, "<< /Type /OCG /Name (a) >>"),
            (5, HELVETICA_WIN_ANSI),
        ],
    )
}

fn category_builds(data: &[u8]) -> usize {
    CATEGORY_BUILDS.set(0);
    assert!(converts(data).contains('x'));
    CATEGORY_BUILDS.get()
}

#[test]
fn shared_xobject_and_property_dictionaries_are_read_once() {
    for (category, operator) in [("XObject", "/N1 Do"), ("Properties", "/OC /N1 BDC EMC")] {
        let content = format!("BT /F1 12 Tf 72 700 Td (x) Tj ET {operator}");
        let few = category_builds(&other_category_pdf(16, 2_000, category, &content));
        let many = category_builds(&other_category_pdf(128, 2_000, category, &content));
        assert_eq!(few, many, "{category}");
        assert!(many <= 4, "{category}: {many}");
    }
}

fn big_form_pdf(pages: usize, entries: usize) -> Vec<u8> {
    let names = font_names(entries);
    let form = format!(
        "<< /Type /XObject /Subtype /Form /BBox [0 0 612 792] /Resources << /Font << {names} >> >> /Length 33 >>\nstream\nBT /F1 12 Tf 72 600 Td (x) Tj ET\nendstream"
    );
    let page = vec![("/Resources << /XObject << /X1 8 0 R >> >>", "/X1 Do"); pages];
    document("", &page, &[(5, HELVETICA_WIN_ANSI), (8, &form)])
}

#[test]
fn a_form_used_by_every_page_reads_its_font_dictionary_once() {
    let few = font_parses(&big_form_pdf(8, 1_500));
    let many = font_parses(&big_form_pdf(64, 1_500));
    assert_eq!(few, many);
    assert!(many <= 4, "{many}");
}

fn xobject_page(entries: &str, objects: &[(u32, &str)]) -> Vec<u8> {
    let resources = format!("<< /Font << /F1 5 0 R >> /XObject << {entries} >> >>");
    let mut all = vec![(3, resources.as_str()), (5, HELVETICA_WIN_ANSI)];
    all.extend_from_slice(objects);
    document(
        "",
        &[(
            "/Resources 3 0 R",
            "BT /F1 12 Tf 72 700 Td (x) Tj ET /N1 Do",
        )],
        &all,
    )
}

fn form(text: &str) -> String {
    let content = format!("BT /F1 12 Tf 72 600 Td ({text}) Tj ET");
    format!(
        "<< /Type /XObject /Subtype /Form /BBox [0 0 612 792] /Resources << /Font << /F1 5 0 R >> >> /Length {} >>\nstream\n{content}\nendstream",
        content.len()
    )
}

#[test]
fn the_last_xobject_with_a_repeated_name_wins() {
    let (first, last) = (form("first"), form("last"));
    let data = xobject_page("/N1 6 0 R /N1 7 0 R", &[(6, &first), (7, &last)]);
    let text = converts(&data);
    assert!(text.contains("last") && !text.contains("first"), "{text}");
}

#[test]
fn a_malformed_xobject_dictionary_refuses_on_every_page_that_uses_it() {
    let data = xobject_page("/N1 6 0 R", &[(6, &form("a"))]);
    assert!(converts(&data).contains('a'));
    let broken = document(
        "",
        &[
            ("/Resources 3 0 R", "/N1 Do"),
            ("/Resources 3 0 R", "/N1 Do"),
        ],
        &[(3, "<< /XObject 6 0 R >>"), (6, "[1 2]")],
    );
    let error = parse_pdf(
        &broken,
        &ProcessingLimits::default(),
        &WorkControl::default(),
    )
    .expect_err("a non-dictionary XObject category refuses");
    assert_eq!(error.code(), SafetyCode::Malformed);
}

fn scanned_pdf(pages: usize, entries: usize) -> Vec<u8> {
    let names = font_names(entries);
    let resources = format!("<< /Font << {names} >> /XObject << /Im1 7 0 R >> >>");
    let image = "<< /Type /XObject /Subtype /Image /Width 1 /Height 1 /ColorSpace /DeviceGray /BitsPerComponent 8 /Filter /DCTDecode /Decode [1 0] /Length 1 >>\nstream\nx\nendstream";
    let page = vec![
        (
            "/Resources 3 0 R",
            "BT 3 Tr /F1 12 Tf 72 700 Td (x) Tj ET q 100 0 0 100 0 0 cm /Im1 Do Q"
        );
        pages
    ];
    document(
        "",
        &page,
        &[(3, &resources), (5, HELVETICA_WIN_ANSI), (7, image)],
    )
}

#[test]
fn the_second_pass_over_a_page_with_invisible_text_reuses_the_document_cache() {
    let few = font_parses(&scanned_pdf(8, 1_500));
    let many = font_parses(&scanned_pdf(64, 1_500));
    assert_eq!(few, many);
    assert!(many <= 5, "{many}");
}
