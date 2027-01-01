use std::fs;

use iqleb_core::rich_content::{inspect_pdf, read_pdf, DocumentPageContent, PageElementContent};

use super::pdf_import_support::{assert_text_positions, fixture, write_flate_pdf, write_pdf};

#[test]
fn multiline_text_operators_use_the_line_origin() {
    let directory = tempfile::tempdir().unwrap();
    for initial in ["72 720 Td", "1 0 0 1 72 720 Tm"] {
        for first in ["(Line One) Tj", "[(Line One)] TJ"] {
            for (next, last, step) in [
                ("0 -14 Td (Line Two) Tj", "0 -14 Td (Line Three) Tj", 14),
                ("0 -14 TD (Line Two) Tj", "0 -14 TD (Line Three) Tj", 14),
                ("12 TL T* (Line Two) Tj", "T* (Line Three) Tj", 12),
                ("12 TL (Line Two) '", "(Line Three) '", 12),
                ("12 TL 0 0 (Line Two) \"", "0 0 (Line Three) \"", 12),
            ] {
                let content = format!("BT /F1 12 Tf {initial} {first} {next} {last} ET");
                let control_content = format!(
                    "BT /F1 12 Tf 1 0 0 1 72 720 Tm (Line One) Tj \
                     1 0 0 1 72 {} Tm (Line Two) Tj \
                     1 0 0 1 72 {} Tm (Line Three) Tj ET",
                    720 - step,
                    720 - 2 * step,
                );
                let control = write_pdf(&directory, "control.pdf", &control_content);
                let control = read_pdf(&control).unwrap().document;
                for compressed in [false, true] {
                    let path = if compressed {
                        write_flate_pdf(&directory, "lines.pdf", &content)
                    } else {
                        write_pdf(&directory, "lines.pdf", &content)
                    };
                    let before = fs::read(&path).unwrap();
                    let report = read_pdf(&path)
                        .unwrap_or_else(|error| panic!("{content}, Flate={compressed}: {error}"));
                    assert_eq!(report.document.pages, control.pages, "{content}");
                    assert_text_positions(
                        &path,
                        &[
                            ("Line One", 914_400, 762_000),
                            ("Line Two", 914_400, (60 + step) * 12_700),
                            ("Line Three", 914_400, (60 + 2 * step) * 12_700),
                        ],
                    );
                    assert_eq!(fs::read(&path).unwrap(), before);
                }
            }
        }
    }
}

#[test]
fn text_line_origins_follow_offsets_and_reset_between_text_objects() {
    let directory = tempfile::tempdir().unwrap();
    for content in [
        "BT /F1 12 Tf 72 720 Td (First) Tj 6 -14 Td (Second) Tj -6 -14 TD (Third) Tj ET",
        "BT /F1 12 Tf 72 720 Td (First) Tj 1 0 0 1 78 706 Tm (Second) Tj -6 -14 Td (Third) Tj ET",
        "BT /F1 12 Tf 72 720 Td (First) Tj ET BT 78 706 Td (Second) Tj ET BT 72 692 Td (Third) Tj ET",
    ] {
        let path = write_pdf(&directory, "resets.pdf", content);
        assert_text_positions(
            &path,
            &[
                ("First", 914_400, 762_000),
                ("Second", 990_600, 939_800),
                ("Third", 914_400, 1_117_600),
            ],
        );
    }
}

#[test]
fn quoted_text_advances_the_text_position_without_moving_the_line_origin() {
    let directory = tempfile::tempdir().unwrap();
    for quote in ["(B) '", "0 0 (B) \""] {
        let content =
            format!("BT /F1 12 Tf 12 TL 72 720 Td (A) Tj {quote} (C) Tj 0 -14 Td (D) Tj ET");
        let path = write_pdf(&directory, "quotes.pdf", &content);
        assert_text_positions(
            &path,
            &[
                ("A", 914_400, 762_000),
                ("BC", 914_400, 914_400),
                ("D", 914_400, 1_092_200),
            ],
        );
        let DocumentPageContent::Semantic(elements) =
            &read_pdf(&path).unwrap().document.pages[0].content
        else {
            panic!("expected semantic text");
        };
        assert_eq!(elements[1].bounds.width_emu, 152_400, "{quote}");
    }
}

#[test]
fn runs_shown_along_one_line_join_into_one_positioned_line() {
    let directory = tempfile::tempdir().unwrap();
    for (content, top) in [
        ("BT /F1 12 Tf 72 720 Td (Hello ) Tj (World) Tj ET", 762_000),
        ("BT /F1 12 Tf 72 720 Td [(Hello)-333(World)] TJ ET", 762_000),
        (
            "BT /F1 12 Tf 72 720 Td [(Hello) -333] TJ /F1 12 Tf (World) Tj ET",
            762_000,
        ),
        (
            "BT /F1 12 Tf 72 720 Td (Hello ) Tj /F1 18 Tf (World) Tj ET",
            685_800,
        ),
    ] {
        let path = write_pdf(&directory, "line.pdf", content);
        assert_text_positions(&path, &[("Hello World", 914_400, top)]);
    }
}

#[test]
fn multiline_text_line_origin_continues_across_content_streams() {
    let directory = tempfile::tempdir().unwrap();
    let first = "BT /F1 12 Tf 72 720 Td (Line One) Tj";
    let next = "0 -14 Td (Line Two) Tj ET";
    let path = write_pdf(&directory, "array.pdf", first);
    let source = fs::read_to_string(&path).unwrap();
    let stream = format!(
        "6 0 obj\n<< /Length {} >>\nstream\n{next}\nendstream\nendobj\n",
        next.len(),
    );
    fs::write(
        &path,
        source
            .replace("/Contents 4 0 R", "/Contents [4 0 R 6 0 R]")
            .replace("trailer", &format!("{stream}trailer")),
    )
    .unwrap();
    let scalar = write_pdf(&directory, "scalar.pdf", &format!("{first} {next}"));
    let expected = [
        ("Line One", 914_400, 762_000),
        ("Line Two", 914_400, 939_800),
    ];
    assert_text_positions(&path, &expected);
    assert_text_positions(&scalar, &expected);
    assert_eq!(
        read_pdf(&path).unwrap().document,
        read_pdf(&scalar).unwrap().document
    );
}

#[test]
fn contents_arrays_match_scalar_stream_controls() {
    for name in ["ordered", "text-state", "graphics-state", "repeated"] {
        let scalar = read_pdf(&fixture(&format!("contents-{name}-scalar.pdf")))
            .expect("scalar control imports");
        let array = read_pdf(&fixture(&format!("contents-{name}-array.pdf")))
            .expect("Contents array imports");
        assert_eq!(array.document, scalar.document, "{name}");
    }
}

#[test]
fn contents_lookup_uses_only_the_exact_outer_dictionary_key() {
    let directory = tempfile::tempdir().unwrap();
    let control_path = write_pdf(
        &directory,
        "control.pdf",
        "BT /F1 12 Tf 72 720 Td (First) Tj ET",
    );
    let source = fs::read_to_string(&control_path).unwrap();
    for entry in [
        "",
        "/Contents []",
        "/ContentsExtra 4 0 R",
        "/Private << /Contents 4 0 R >>",
        "/Private [(literal /Contents 4 0 R) << /Contents 4 0 R >>]",
        "/Private (escaped \\( /Contents 4 0 R)",
        "/Private <2F436F6E74656E7473>",
        "/Private /Contents",
        "% /Contents 4 0 R\n",
    ] {
        let path = directory.path().join("empty.pdf");
        fs::write(&path, source.replace("/Contents 4 0 R", entry)).unwrap();
        let report = read_pdf(&path).unwrap();
        assert!(
            matches!(&report.document.pages[0].content, DocumentPageContent::Semantic(elements) if elements.is_empty()),
            "{entry}"
        );
    }
    let control = read_pdf(&control_path).unwrap();
    for entry in [
        "/Contents[4 0 R]",
        "/Contents [ % stream\n4% object\n0% generation\nR\n]",
        "/Contents\0[4\0 0\0 R]",
        "/Private << /Contents 99 0 R >> /Contents 4 0 R",
    ] {
        let path = directory.path().join("content.pdf");
        fs::write(&path, source.replace("/Contents 4 0 R", entry)).unwrap();
        let report = read_pdf(&path).unwrap();
        assert_eq!(report.document.pages, control.document.pages, "{entry}");
    }
}

#[test]
fn representative_pdf_preserves_page_metadata_positioned_text_and_basic_images() {
    let path = fixture("representative.pdf");
    let before = fs::read(&path).expect("source bytes before import");

    let report = read_pdf(&path).expect("representative PDF imports");
    let page = &report.document.pages[0];
    assert_eq!(report.pages, 1);
    assert_eq!(
        report.document.metadata.title.as_deref(),
        Some("PDF-1 representative")
    );
    assert_eq!(page.number, 1);
    assert_eq!(page.canvas.width_emu, 7_772_400);
    assert_eq!(page.canvas.height_emu, 10_058_400);
    let elements = match &page.content {
        DocumentPageContent::Semantic(elements) => elements,
        other => panic!("expected semantic page, found {other:?}"),
    };
    assert_eq!(elements.len(), 3);
    assert!(matches!(&elements[0].content, PageElementContent::Image(_)));
    assert!(matches!(
        &elements[1].content,
        PageElementContent::Paragraph(_)
    ));
    assert!(matches!(
        &elements[2].content,
        PageElementContent::Paragraph(_)
    ));
    let first_text = match &elements[1].content {
        PageElementContent::Paragraph(paragraph) => &paragraph.runs[0].text,
        _ => unreachable!(),
    };
    assert_eq!(first_text, "Hello PDF");
    assert_eq!(elements[1].bounds.x_emu, 914_400);
    assert_eq!(report.document.media.len(), 1);
    assert_eq!(
        report
            .document
            .media
            .values()
            .next()
            .expect("JPEG catalog entry")
            .media_type,
        "image/jpeg"
    );
    assert!(report.document.sections.is_empty());
    assert_eq!(fs::read(&path).expect("source bytes after import"), before);
    report
        .document
        .validate()
        .expect("canonical PDF model is valid");

    let inspection = inspect_pdf(&path).expect("inspect PDF");
    assert_eq!(inspection.pages, 1);
    assert_eq!(inspection.positioned_text, 2);
    assert_eq!(inspection.images, 1);
    assert!(inspection.text_preview.contains("Hello PDF"));
}
