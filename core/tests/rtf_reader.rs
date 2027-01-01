use crate::rtf_support::{blocks, count, diagnostic, paragraphs, read, tables, text};

use iqleb_core::rich_content::{
    read_rtf_bytes, Document, DocumentBlock, HeadingLevel, ParagraphAlignment, TextDirection,
};

#[test]
fn textedit_paragraphs_keep_run_formatting_and_report_what_the_model_drops() {
    let document = read("textedit");
    let paragraphs = paragraphs(&document);
    assert_eq!(paragraphs.len(), 3);
    assert_eq!(text(paragraphs[0]), "Quarterly report");
    assert!(paragraphs[0].runs[0].style.bold);
    assert_eq!(paragraphs[0].runs[0].style.font_size_half_points, Some(36));
    let runs = &paragraphs[1].runs;
    let styled = |wanted: &str| runs.iter().find(|run| run.text == wanted).expect(wanted);
    assert!(styled("bold").style.bold);
    assert!(styled("italic").style.italic);
    assert!(styled("underlined").style.underline);
    assert!(styled("struck").style.strikethrough);
    assert!(text(paragraphs[1]).contains("caf\u{e9} with struck text."));
    assert!(text(paragraphs[2]).contains("and a line\nbreak."));
    assert_eq!(count(&document, "text formatting"), 1);
}

#[test]
fn wordpad_alignment_and_emphasis_are_read() {
    let document = read("wordpad");
    let paragraphs = paragraphs(&document);
    let alignments: Vec<_> = paragraphs.iter().map(|p| p.style.alignment).collect();
    assert_eq!(
        alignments,
        [
            ParagraphAlignment::Start,
            ParagraphAlignment::Center,
            ParagraphAlignment::End,
            ParagraphAlignment::Justify
        ]
    );
    assert_eq!(text(paragraphs[0]), "Hello WordPad user");
    assert!(paragraphs[0].runs.iter().any(|run| run.style.bold));
    assert!(paragraphs[1].runs[0].style.italic);
    assert!(paragraphs[2].runs[0].style.underline);
    assert_eq!(paragraphs[3].runs[0].style.font_size_half_points, Some(28));
}

#[test]
fn word_headings_come_from_outline_levels_and_style_names() {
    let document = read("word_styles_lists");
    let paragraphs = paragraphs(&document);
    assert_eq!(paragraphs[0].style.heading, Some(HeadingLevel::Level1));
    assert_eq!(text(paragraphs[0]), "Main heading");
    assert!(paragraphs[0].runs.iter().all(|run| !run.style.bold));
    assert_eq!(paragraphs[1].style.heading, Some(HeadingLevel::Level2));
    assert_eq!(paragraphs[2].style.heading, None);
}

#[test]
fn word_lists_read_bullets_numbers_levels_and_legacy_groups() {
    let document = read("word_styles_lists");
    let items: Vec<_> = paragraphs(&document)
        .into_iter()
        .filter_map(|paragraph| {
            paragraph.list.as_ref().map(|item| {
                (
                    text(paragraph),
                    item.level,
                    item.number,
                    item.marker.clone(),
                )
            })
        })
        .collect();
    let item = |label: &str, level: u8, number: Option<u32>, marker: &str| {
        (label.to_owned(), level, number, marker.to_owned())
    };
    assert_eq!(
        items,
        [
            item("Bullet one", 0, None, "\u{2022}"),
            item("Nested bullet", 1, None, "\u{2022}"),
            item("First step", 0, Some(1), "1."),
            item("Second step", 0, Some(2), "2."),
            item("Nested step", 1, Some(1), "a."),
            item("Third step", 0, Some(3), "3."),
            item("Legacy bullet", 0, None, "\u{2022}"),
        ]
    );
    let closing = paragraphs(&document).into_iter().last().unwrap();
    assert!(closing.list.is_none(), "{:?}", closing);
}

#[test]
fn tables_become_rows_of_cells_between_paragraphs() {
    let document = read("table");
    assert!(matches!(blocks(&document)[0], DocumentBlock::Paragraph(_)));
    assert!(matches!(blocks(&document)[2], DocumentBlock::Paragraph(_)));
    let tables = tables(&document);
    assert_eq!(tables.len(), 1);
    let rows = &tables[0].rows;
    assert_eq!(rows.len(), 3);
    assert!(rows.iter().all(|row| row.cells.len() == 2));
    assert_eq!(text(&rows[0].cells[0].paragraphs[0]), "Name");
    assert!(rows[0].cells[0].paragraphs[0].runs[0].style.bold);
    assert_eq!(text(&rows[1].cells[1].paragraphs[0]), "1");
    assert_eq!(rows[2].cells[0].paragraphs.len(), 2);
    assert_eq!(text(&rows[2].cells[0].paragraphs[1]), "second line");
    assert!(rows[2].cells[1].paragraphs[0].runs.is_empty());
}

#[test]
fn only_inert_hyperlinks_keep_their_target() {
    let document = read("hyperlinks");
    let paragraphs = paragraphs(&document);
    let link_of = |paragraph: usize| {
        paragraphs[paragraph].runs.iter().find_map(|run| {
            run.link
                .as_ref()
                .map(|link| (run.text.clone(), link.target.clone()))
        })
    };
    assert_eq!(
        link_of(0),
        Some((
            "the site".to_owned(),
            "https://example.com/page?a=1".to_owned()
        ))
    );
    assert_eq!(
        link_of(1),
        Some(("person".to_owned(), "mailto:person@example.com".to_owned()))
    );
    assert_eq!(
        link_of(2),
        Some(("to chapter".to_owned(), "#chapter1".to_owned()))
    );
    assert_eq!(link_of(3), None);
    assert!(text(paragraphs[3]).contains("bad link"));
    assert!(text(paragraphs[3]).contains("local file"));
    assert_eq!(count(&document, "unsafe hyperlink target"), 2);
}

#[test]
fn fields_other_than_hyperlinks_keep_their_result_and_are_counted() {
    let document = read("hyperlinks");
    assert_eq!(text(paragraphs(&document)[4]), "Page 7 of kept result.");
    assert_eq!(count(&document, "field"), 2);
}

#[test]
fn png_and_jpeg_pictures_are_kept_and_other_types_are_counted() {
    let document = read("images");
    assert_eq!(document.media.len(), 3);
    let types: Vec<_> = document
        .media
        .values()
        .map(|media| media.media_type.as_str())
        .collect();
    assert_eq!(types, ["image/png", "image/jpeg", "image/png"]);
    let images: Vec<_> = blocks(&document)
        .iter()
        .filter_map(|block| match block {
            DocumentBlock::Image(image) => Some(image),
            _ => None,
        })
        .collect();
    assert_eq!(images.len(), 3);
    let size = images[0].size.expect("goal size");
    assert_eq!((size.width_emu, size.height_emu), (300 * 635, 300 * 635));
    let from_pixels = images[2].size.expect("pixel size");
    assert_eq!(
        (from_pixels.width_emu, from_pixels.height_emu),
        (9_525, 9_525)
    );
    assert_eq!(count(&document, "picture"), 1);
    assert_eq!(text(paragraphs(&document)[0]), "Before");
    assert_eq!(text(paragraphs(&document).last().unwrap()), "After");
}

#[test]
fn binary_picture_data_is_read_after_bin() {
    let document = read("binary_image");
    assert_eq!(document.media.len(), 1);
    assert_eq!(&document.media.values().next().unwrap().bytes[1..4], b"PNG");
    assert_eq!(text(paragraphs(&document).last().unwrap()), "After binary");
}

#[test]
fn arabic_text_keeps_logical_order_direction_and_code_page() {
    let document = read("arabic");
    let paragraphs = paragraphs(&document);
    assert_eq!(
        text(paragraphs[0]),
        "\u{645}\u{631}\u{62d}\u{628}\u{627} \u{628}\u{627}\u{644}\u{62a}\u{638}\u{64a}\u{645}"
    );
    assert_eq!(paragraphs[0].style.direction, TextDirection::RightToLeft);
    assert_eq!(paragraphs[0].style.alignment, ParagraphAlignment::Start);
    assert_eq!(
        paragraphs[0].runs[0].style.direction,
        Some(TextDirection::RightToLeft)
    );
    assert_eq!(
        text(paragraphs[1]),
        "Mixed \u{645}\u{631}\u{62d}\u{628}\u{627} English"
    );
    assert_eq!(paragraphs[1].style.direction, TextDirection::LeftToRight);
    let arabic_run = paragraphs[1]
        .runs
        .iter()
        .find(|run| run.text.starts_with('\u{645}'));
    assert_eq!(
        arabic_run.unwrap().style.direction,
        Some(TextDirection::RightToLeft)
    );
    assert_eq!(text(paragraphs[2]), "\u{639}\u{646}\u{648}\u{627}\u{646}");
    assert!(paragraphs[2].runs[0].style.bold);
}

#[test]
fn hebrew_text_unicode_pairs_and_fallback_counts_are_read() {
    let document = read("hebrew");
    let paragraphs = paragraphs(&document);
    assert_eq!(
        text(paragraphs[0]),
        "\u{5e9}\u{5dc}\u{5d5}\u{5dd} \u{5d4}\u{5de}\u{5d5}\u{5dc}\u{5d3}"
    );
    assert_eq!(text(paragraphs[1]), "\u{5e9}\u{5dc}\u{5d5}\u{5dd}");
    assert_eq!(
        text(paragraphs[2]),
        "Emoji \u{1f600} and uc0 \u{20ac}x\u{20ac}end"
    );
}

fn parse(body: &str) -> Document {
    read_rtf_bytes(format!("{{\\rtf1\\ansi\\ansicpg1252 {body}}}").as_bytes())
        .unwrap()
        .document
}

fn texts(body: &str) -> Vec<String> {
    paragraphs(&parse(body)).into_iter().map(text).collect()
}

#[test]
fn text_deleted_with_tracked_changes_is_omitted_and_counted() {
    let document = parse(
        r"Costs {\deleted 1{\b 00}\par }{\revised 200} euros{\mvf moved}\deleted x\deleted0 .\par",
    );
    let found: Vec<String> = paragraphs(&document).into_iter().map(text).collect();
    assert_eq!(found, ["Costs 200 euros."]);
    assert_eq!(count(&document, "tracked changes"), 2);
}

#[test]
fn section_column_and_nested_cell_breaks_keep_text_apart() {
    assert_eq!(texts(r"One\sect Two\sect\par"), ["One", "Two", ""]);
    assert_eq!(texts(r"One\column Two\par"), ["One\nTwo"]);
    let nested = parse(
        r"\trowd\cellx4000\pard\intbl\itap2 one\nestcell two\nestcell{\*\nesttableprops\trowd\cellx1000\nestrow}{\nonesttables\par}\pard\intbl outer\cell\row",
    );
    let cell = &tables(&nested)[0].rows[0].cells[0];
    let found: Vec<String> = cell.paragraphs.iter().map(text).collect();
    assert_eq!(found, ["one", "two", "outer"]);
}

#[test]
fn link_targets_and_titles_keep_characters_beyond_ascii() {
    let document = parse(
        r#"{\info{\title Jos\u233\'e9}}{\field{\*\fldinst{HYPERLINK "http://ex.com/caf\'e9/\u1078?x"}}{\fldrslt link}}\par"#,
    );
    assert_eq!(document.metadata.title.as_deref(), Some("José"));
    let link = paragraphs(&document)[0].runs[0].link.as_ref().unwrap();
    assert_eq!(link.target, "http://ex.com/café/жx");
}

#[test]
fn an_incomplete_link_target_is_never_written() {
    let long = "a".repeat(5000);
    for target in [long.as_str(), r"\u-10179?"] {
        let document = parse(&format!(
            r#"{{\field{{\*\fldinst{{HYPERLINK "http://ex.com/{target}"}}}}{{\fldrslt link}}}}\par"#
        ));
        let paragraph = paragraphs(&document)[0];
        assert_eq!(text(paragraph), "link");
        assert!(paragraph.runs.iter().all(|run| run.link.is_none()));
        assert_eq!(document.diagnostics.len(), 1);
    }
}

#[test]
fn the_unicode_half_of_an_upr_group_is_read() {
    let body = r"{\info{\upr{\title Jos?}{\*\ud{\title Jos\u233\'e9}}}}x{\upr{Jos?}{\*\ud{Jos\u233\'e9}}}y\par";
    let document = parse(body);
    assert_eq!(document.metadata.title.as_deref(), Some("José"));
    assert_eq!(text(paragraphs(&document)[0]), "xJoséy");
}

#[test]
fn metadata_hidden_text_and_dropped_content_are_reported_with_counts() {
    let document = read("dropped_content");
    assert_eq!(document.metadata.title.as_deref(), Some("Report title"));
    assert_eq!(document.metadata.authors, ["Jane Doe"]);
    assert_eq!(document.metadata.subject.as_deref(), Some("Subjects"));
    assert_eq!(document.metadata.keywords, ["one", "two", "three"]);
    let paragraphs = paragraphs(&document);
    assert_eq!(paragraphs.len(), 2);
    assert_eq!(
        text(paragraphs[0]),
        "Visible  text mono red marked gone done."
    );
    assert_eq!(text(paragraphs[1]), "After controls");
    assert_eq!(count(&document, "headers and footers"), 2);
    assert_eq!(count(&document, "footnote"), 1);
    assert_eq!(count(&document, "embedded object"), 1);
    assert_eq!(count(&document, "hidden text"), 1);
    assert_eq!(count(&document, "text formatting"), 3);
    assert!(diagnostic(&document, "control character U+0000").is_some());
    assert!(diagnostic(&document, "control character U+0001").is_some());
}

#[test]
fn minimal_document_reads() {
    let document = read("minimal");
    assert_eq!(text(paragraphs(&document)[0]), "Hello");
    assert!(document.diagnostics.is_empty());
}

fn body_text(rtf: &str) -> String {
    let document = iqleb_core::rich_content::read_rtf_bytes(rtf.as_bytes())
        .expect("readable")
        .document;
    text(paragraphs(&document)[0])
}

#[test]
fn text_without_a_font_control_uses_the_charset_of_the_default_font() {
    assert_eq!(
        body_text(
            r"{\rtf1\ansi\ansicpg1252\deff0{\fonttbl{\f0\fcharset204 A;}}\pard \'cf\'f0\par}"
        ),
        "Пр"
    );
}

#[test]
fn a_double_byte_font_charset_is_refused_instead_of_read_as_latin() {
    use iqleb_core::rich_content::{read_rtf_bytes, RtfReadError};
    for (charset, page) in [
        (77, 10_000),
        (78, 10_001),
        (79, 10_003),
        (80, 10_008),
        (81, 10_002),
        (128, 932),
        (129, 949),
        (130, 1361),
        (134, 936),
        (136, 950),
        (163, 1258),
    ] {
        let rtf = format!(
            r"{{\rtf1\ansi\ansicpg1252{{\fonttbl{{\f0 A;}}{{\f1\fcharset{charset} B;}}}}\f1 \'c4\'e3\par}}"
        );
        assert_eq!(
            read_rtf_bytes(rtf.as_bytes()).unwrap_err(),
            RtfReadError::UnreadableCodePage { page }
        );
    }
}

#[test]
fn libreoffice_writer_file_reads_headings_lists_table_pictures_links_and_scripts() {
    let document = read("libreoffice-24.2");
    let paragraphs = paragraphs(&document);
    let headings: Vec<_> = paragraphs
        .iter()
        .filter_map(|paragraph| {
            paragraph
                .style
                .heading
                .map(|level| (level, text(paragraph)))
        })
        .collect();
    let heading = |level: HeadingLevel, label: &str| (level, label.to_owned());
    assert_eq!(
        headings,
        [
            heading(HeadingLevel::Level1, "Fixture report"),
            heading(HeadingLevel::Level2, "Lists"),
            heading(HeadingLevel::Level2, "Table"),
            heading(HeadingLevel::Level2, "Pictures"),
            heading(HeadingLevel::Level2, "Links"),
            heading(HeadingLevel::Level2, "Scripts"),
        ]
    );
    let items: Vec<_> = paragraphs
        .iter()
        .filter(|paragraph| paragraph.style.heading.is_none())
        .filter_map(|paragraph| {
            paragraph.list.as_ref().map(|item| {
                (
                    text(paragraph),
                    item.level,
                    item.number,
                    item.marker.clone(),
                )
            })
        })
        .collect();
    let item = |label: &str, number: Option<u32>, marker: &str| {
        (label.to_owned(), 0, number, marker.to_owned())
    };
    assert_eq!(
        items,
        [
            item("First bullet", None, "\u{2022}"),
            item("Second bullet", None, "\u{2022}"),
            item("First step", Some(1), "1."),
            item("Second step", Some(2), "2."),
        ]
    );
    let tables = tables(&document);
    assert_eq!(tables.len(), 1);
    let cells: Vec<Vec<String>> = tables[0]
        .rows
        .iter()
        .map(|row| {
            row.cells
                .iter()
                .map(|cell| text(&cell.paragraphs[0]))
                .collect()
        })
        .collect();
    assert_eq!(cells, [["Name", "Count"], ["Apples", "3"]]);
    let types: Vec<_> = document
        .media
        .values()
        .map(|media| media.media_type.as_str())
        .collect();
    assert_eq!(types[..2], ["image/png", "image/jpeg"]);
    let sizes: Vec<_> = blocks(&document)
        .iter()
        .filter_map(|block| match block {
            DocumentBlock::Image(image) => image.size.map(|size| (size.width_emu, size.height_emu)),
            _ => None,
        })
        .collect();
    assert_eq!(sizes[..2], [(457_200, 457_200), (457_200, 457_200)]);
    let links: Vec<_> = paragraphs
        .iter()
        .flat_map(|paragraph| &paragraph.runs)
        .filter_map(|run| {
            run.link
                .as_ref()
                .map(|link| (run.text.as_str(), link.target.as_str()))
        })
        .collect();
    assert_eq!(
        links,
        [
            ("the site", "https://example.com/page"),
            ("person", "mailto:person@example.com"),
        ]
    );
    let scripts = &paragraphs[paragraphs.len() - 2..];
    assert_eq!(
        text(scripts[0]),
        "\u{645}\u{631}\u{62d}\u{628}\u{627} \u{628}\u{627}\u{644}\u{639}\u{627}\u{644}\u{645}"
    );
    assert_eq!(
        text(scripts[1]),
        "\u{5e9}\u{5dc}\u{5d5}\u{5dd} \u{5e2}\u{5d5}\u{5dc}\u{5dd}"
    );
    for paragraph in scripts {
        assert_eq!(paragraph.style.direction, TextDirection::RightToLeft);
        assert_eq!(paragraph.style.alignment, ParagraphAlignment::Start);
    }
    assert_eq!(count(&document, "text formatting"), 2);
    assert_eq!(document.diagnostics.len(), 1);
}

#[test]
fn libreoffice_headings_in_an_outline_list_without_numbers_are_not_list_items() {
    let document = read("libreoffice-24.2");
    let listed: Vec<_> = paragraphs(&document)
        .into_iter()
        .filter(|paragraph| paragraph.style.heading.is_some() && paragraph.list.is_some())
        .map(text)
        .collect();
    assert!(listed.is_empty(), "{listed:?}");
}

#[test]
fn libreoffice_pictures_anchored_to_a_character_are_kept() {
    let document = read("libreoffice-24.2");
    assert_eq!(document.media.len(), 3);
    assert!(paragraphs(&document)
        .iter()
        .any(|paragraph| text(paragraph) == "Anchored picture."));
}

const PNG_HEX: &str = "89504e470d0a1a0a0000000d4948445200000001000000010802000000907753de0000000c49444154789c63f8cfc0000003010100c9fe92ef0000000049454e44ae426082";

fn read_body(body: &str) -> Document {
    read_rtf_bytes(format!("{{\\rtf1\\ansi\\deff0 {body}}}").as_bytes())
        .expect("the document reads")
        .document
}

fn read_shape(shape: &str) -> Document {
    read_body(&format!("\\pard Before{shape}After\\par"))
}

#[test]
fn a_word_shape_with_its_picture_in_the_instance_and_the_result_reads_one_picture() {
    let document = read_shape(&format!(
        "{{\\shp{{\\*\\shpinst\\shpleft0\\shpright300{{\\sp{{\\sn fillBlip}}{{\\sv {{\\pict\\pngblip {PNG_HEX}}}}}}}{{\\sp{{\\sn pib}}{{\\sv {{\\pict\\picwgoal300\\pichgoal300\\pngblip {PNG_HEX}}}}}}}}}{{\\shprslt{{\\*\\shppict{{\\pict\\pngblip {PNG_HEX}}}}}{{\\nonshppict{{\\pict\\wmetafile8 0100}}}}}}}}"
    ));
    assert_eq!(document.media.len(), 1);
    assert!(diagnostic(&document, "picture").is_none());
    let text: String = paragraphs(&document).into_iter().map(text).collect();
    assert_eq!(text, "BeforeAfter");
}

fn grouped_picture(result: &str) -> String {
    format!(
        "{{\\shp{{\\*\\shpinst{{\\shpgrp{{\\shp{{\\*\\shpinst{{\\sp{{\\sn pib}}{{\\sv {{\\pict\\pngblip {PNG_HEX}}}}}}}}}}}{{\\shp{{\\*\\shpinst{{\\shptxt \\pard Figure 1\\par}}}}}}}}}}{{\\shprslt\\par\\pard\\qr {{\\pict\\pngblip {PNG_HEX}}}{result}\\par}}}}"
    )
}

#[test]
fn the_caption_of_a_grouped_picture_is_read_from_the_shape_result() {
    let document = read_shape(&format!(
        "\\qc {}",
        grouped_picture("\\par\\pard\\qr Figure 1\\par\\pard A cube")
    ));
    assert_eq!(document.media.len(), 1);
    assert!(diagnostic(&document, "picture").is_none());
    let found: Vec<_> = paragraphs(&document)
        .into_iter()
        .map(|paragraph| (text(paragraph), paragraph.style.alignment))
        .collect();
    assert_eq!(
        found,
        [
            ("Before".to_owned(), ParagraphAlignment::Center),
            ("Figure 1".to_owned(), ParagraphAlignment::End),
            ("A cube".to_owned(), ParagraphAlignment::Start),
            ("After".to_owned(), ParagraphAlignment::Center),
        ]
    );
}

const LISTS: &str = "{\\*\\listtable{\\list{\\listlevel\\levelnfc0}\\listid1}}{\\*\\listoverridetable{\\listoverride\\listid1\\ls1}}";

fn described(document: &Document) -> Vec<(String, Option<u32>, Option<u8>)> {
    paragraphs(document)
        .into_iter()
        .map(|paragraph| {
            let number = paragraph.list.as_ref().and_then(|item| item.number);
            (text(paragraph), number, paragraph.continues_item)
        })
        .collect()
}

#[test]
fn a_numbered_item_with_a_captioned_grouped_picture_is_counted_once() {
    let picture = grouped_picture("\\par Figure 1");
    for list in ["\\ls1 ", "{\\*\\pn\\pnlvlbody\\pndec}"] {
        let document = read_body(&format!(
            "{LISTS}\\pard{list}Step one{picture}\\par Step two{picture} goes on{picture}\\par Step three\\par"
        ));
        let caption = || ("Figure 1".to_owned(), None, None);
        assert_eq!(
            described(&document),
            [
                ("Step one".to_owned(), Some(1), None),
                caption(),
                ("Step two".to_owned(), Some(2), None),
                caption(),
                (" goes on".to_owned(), None, Some(0)),
                caption(),
                ("Step three".to_owned(), Some(3), None),
            ],
            "{list}"
        );
    }
}

#[test]
fn a_numbered_item_that_starts_with_a_captioned_grouped_picture_is_counted_once() {
    let picture = grouped_picture("\\par Figure 1");
    let document = read_body(&format!(
        "{LISTS}\\pard\\ls1 {picture}Step one\\par Step two\\par"
    ));
    assert_eq!(
        described(&document),
        [
            ("Figure 1".to_owned(), None, None),
            ("Step one".to_owned(), Some(1), None),
            ("Step two".to_owned(), Some(2), None),
        ]
    );
}

#[test]
fn a_heading_with_a_captioned_grouped_picture_stays_one_heading() {
    let picture = grouped_picture("\\par Figure 1");
    let styles = "{\\stylesheet{\\s1 heading 1;}}";
    for style in ["\\outlinelevel0", "\\s1"] {
        for (rest, remainder) in [("", None), ("{\\b more}", Some("more"))] {
            let document = read_body(&format!(
                "{styles}\\pard{style} Title{picture}{rest}\\par Next\\par\\pard Body\\par"
            ));
            let found: Vec<_> = paragraphs(&document)
                .into_iter()
                .map(|paragraph| (text(paragraph), paragraph.style.heading))
                .collect();
            let level = Some(HeadingLevel::Level1);
            let mut wanted = vec![("Title".to_owned(), level), ("Figure 1".to_owned(), None)];
            wanted.extend(remainder.map(|text| (text.to_owned(), None)));
            wanted.extend([("Next".to_owned(), level), ("Body".to_owned(), None)]);
            assert_eq!(found, wanted, "{style} {rest}");
        }
    }
}

#[test]
fn a_picture_after_a_caption_stays_before_the_next_item() {
    let picture = grouped_picture("\\par Figure 1");
    let document = read_body(&format!(
        "{LISTS}\\pard\\ls1 Step one{picture}{{\\pict\\pngblip {PNG_HEX}}}\\par Step two\\par"
    ));
    let order: Vec<_> = blocks(&document)
        .iter()
        .map(|block| match block {
            DocumentBlock::Paragraph(paragraph) => text(paragraph),
            DocumentBlock::Image(_) => "image".to_owned(),
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(
        order,
        ["Step one", "image", "Figure 1", "image", "Step two"]
    );
}

#[test]
fn a_page_break_after_a_caption_does_not_count_the_item_again() {
    let picture = grouped_picture("\\par Figure 1");
    let document = read_body(&format!(
        "{LISTS}\\pard\\ls1 Step one{picture}\\page more\\par Step two\\par"
    ));
    assert_eq!(
        described(&document),
        [
            ("Step one".to_owned(), Some(1), None),
            ("Figure 1".to_owned(), None, None),
            ("more".to_owned(), None, Some(0)),
            ("Step two".to_owned(), Some(2), None),
        ]
    );
}

#[test]
fn a_grouped_picture_without_a_caption_leaves_the_outer_paragraph_alone() {
    let document = read_shape(&format!("\\qc {}", grouped_picture("\\line")));
    assert_eq!(document.media.len(), 1);
    let paragraphs = paragraphs(&document);
    assert_eq!(paragraphs.len(), 1);
    assert_eq!(text(paragraphs[0]), "BeforeAfter");
    assert_eq!(paragraphs[0].style.alignment, ParagraphAlignment::Center);
}

#[test]
fn a_table_beside_the_repeated_picture_keeps_its_cells() {
    let document = read_shape(&grouped_picture(
        "\\trowd\\cellx100\\cellx200\\intbl Left\\cell Right\\cell\\row\\pard Under",
    ));
    assert_eq!(document.media.len(), 1);
    let cells: Vec<Vec<String>> = tables(&document)[0].rows[0]
        .cells
        .iter()
        .map(|cell| cell.paragraphs.iter().map(text).collect())
        .collect();
    assert_eq!(cells, [["Left"], ["Right"]]);
    let outside: Vec<_> = paragraphs(&document).into_iter().map(text).collect();
    assert_eq!(outside, ["Before", "Under", "After"]);
}

#[test]
fn an_unsupported_shape_picture_is_counted() {
    let document = read_shape("{\\shp{\\*\\shpinst{\\sp{\\sn pib}{\\sv {\\pict\\emfblip 0100}}}}}");
    assert!(document.media.is_empty());
    assert_eq!(count(&document, "picture"), 1);
}

#[test]
fn groups_that_do_not_belong_in_a_shape_change_nothing_outside_it() {
    for group in [
        "{\\fonttbl{\\f0\\fcharset204 A;}}",
        "{\\colortbl;\\red1\\green2\\blue3;}",
        "{\\field{\\*\\fldinst PAGE}{\\fldrslt 1}}",
        "{\\footnote note}",
        "{\\object data}",
        "{\\header top}",
        "{\\*\\pn\\pnlvlblt}",
    ] {
        for shape in [
            format!("{{\\shp{{\\*\\shpinst{group}}}}}"),
            format!("{{\\shp{{\\*\\shpinst{{\\sp{group}}}}}}}"),
            format!("{{\\shp{{\\*\\shpinst{{\\sp{{\\sn pib}}{{\\sv {group}}}}}}}}}"),
        ] {
            let document = read_shape(&format!("{shape}\\f0\\cf1\\'e9 "));
            let alone = read_shape("\\f0\\cf1\\'e9 ");
            assert_eq!(document, alone, "{shape}");
        }
    }
}

#[test]
fn a_list_and_a_footnote_in_a_shape_text_box_leave_the_outer_paragraph_alone() {
    let document = read_shape(
        "{\\shp{\\*\\shpinst{\\shptxt \\pard{\\*\\pn\\pnlvlblt}item{\\footnote note}\\par}}}",
    );
    let paragraphs = paragraphs(&document);
    assert_eq!(paragraphs.len(), 1);
    assert_eq!(text(paragraphs[0]), "BeforeAfter");
    assert!(paragraphs[0].list.is_none());
    assert!(diagnostic(&document, "footnote").is_none());
}

fn symbol_document(body: &str) -> Document {
    let rtf = format!(
        "{{\\rtf1\\ansi\\ansicpg1252\\deff0{{\\fonttbl{{\\f0\\fcharset0 Arial;}}{{\\f1\\ftech\\fcharset2 Symbol;}}{{\\f2\\fnil\\fcharset2{{\\*\\panose 05000000000000000000}}Wingdings;}}{{\\f3\\fcharset0 SYMBOL;}}}}{body}\\par}}"
    );
    read_rtf_bytes(rtf.as_bytes()).unwrap().document
}

fn symbol_text(body: &str) -> String {
    paragraphs(&symbol_document(body))
        .into_iter()
        .map(text)
        .collect()
}

#[test]
fn symbol_font_text_reads_as_the_characters_it_shows() {
    assert_eq!(symbol_text(r"\f0 Dose 5 {\f1 m}g"), "Dose 5 \u{3bc}g");
}

#[test]
fn symbol_font_bytes_map_however_they_are_written() {
    assert_eq!(
        symbol_text(r"\f0 {\f1 m\'6d\u-3987?}"),
        "\u{3bc}\u{3bc}\u{3bc}"
    );
    assert_eq!(symbol_text(r"\f0 {\f1 \{\}\\}"), "{}\u{2234}");
    assert_eq!(symbol_text(r"\f0 {\f1 \'b5\'b1 2}"), "\u{221d}\u{b1} 2");
    assert_eq!(symbol_text(r"\f0 {\f2 \'e0}"), "\u{1f86a}");
    assert_eq!(symbol_text(r"\f0 {\f3 W}"), "\u{3a9}");
}

#[test]
fn symbol_font_follows_groups_and_font_changes() {
    assert_eq!(
        symbol_text(r"\f0 a\f1 b{\b c{\f0 d}e}\f0 f{\f1 g\plain h}"),
        "a\u{3b2}\u{3c7}d\u{3b5}f\u{3b3}h"
    );
}

#[test]
fn a_symbol_default_font_maps_text_with_no_font_control() {
    let read = |body: &str| {
        let rtf = format!(
            "{{\\rtf1\\ansi\\deff0{{\\fonttbl\\f0\\fcharset2 Symbol;\\f1 Arial;}}{body}\\par}}"
        );
        let document = read_rtf_bytes(rtf.as_bytes()).unwrap().document;
        paragraphs(&document)
            .into_iter()
            .map(text)
            .collect::<String>()
    };
    assert_eq!(read(r"m{\f1 m}\plain m"), "\u{3bc}m\u{3bc}");
}

#[test]
fn text_in_other_fonts_is_unchanged() {
    let body = r"\f0 m\'6d\'b5\{\}\\ \u956?\u-3987?\emdash\~";
    assert_eq!(
        symbol_text(body),
        "mm\u{b5}{}\\ \u{3bc}\u{f06d}\u{2014}\u{a0}"
    );
    assert_eq!(
        symbol_text(r"{\f1 \u956?\u109?\emdash\bullet\~}"),
        "\u{3bc}m\u{2014}\u{2022}\u{a0}"
    );
}

#[test]
fn symbol_codes_without_a_character_are_left_out_and_counted() {
    let document = symbol_document(r"\f0 a{\f1 \'80\'f0}b{\v\f1 \'80}");
    assert_eq!(text(paragraphs(&document)[0]), "ab");
    assert_eq!(count(&document, "symbol"), 2);
}

#[test]
fn a_symbol_font_does_not_change_link_targets() {
    let document = symbol_document(
        r#"{\field{\*\fldinst{\f1 HYPERLINK "https://example.com/m"}}{\fldrslt{\f1 m}}}"#,
    );
    let run = &paragraphs(&document)[0].runs[0];
    assert_eq!(run.text, "\u{3bc}");
    assert_eq!(run.link.as_ref().unwrap().target, "https://example.com/m");
}

#[test]
fn font_table_names_are_recognised_as_word_and_macos_write_them() {
    let read = |name: &str| {
        let rtf = format!("{{\\rtf1\\ansi{{\\fonttbl{{\\f0\\fcharset2{name}}}}}\\f0 m\\par}}");
        let document = read_rtf_bytes(rtf.as_bytes()).unwrap().document;
        text(paragraphs(&document)[0])
    };
    for name in [
        r"{\*\panose 05050102010706020507} Symbol{\*\falt Sym};",
        " Symbol",
        " SymbolMT;",
    ] {
        assert_eq!(read(name), "\u{3bc}", "{name}");
    }
    assert_eq!(read(" Wingdings-Regular;"), read(" Wingdings;"));
    assert_ne!(read(" Wingdings;"), "m");
    for name in [r" \'82\'6c Symbol;", " Symbol\u{e9};", " Symbol Neu;"] {
        assert_eq!(read(name), "m", "{name}");
    }
}

#[test]
fn word_associated_font_runs_read_the_symbol_character() {
    assert_eq!(
        symbol_text(r"\f0 5 {\loch\af1\hich\af1\dbch\af31505\loch\f1\uc1\u-3987\'3f}g"),
        "5 \u{3bc}g"
    );
}

#[test]
fn a_symbol_default_font_leaves_document_properties_unchanged() {
    let document = read_rtf_bytes(
        br"{\rtf1\ansi\deff0{\fonttbl{\f0\fcharset2 Symbol;}}{\info{\title m}{\author m}}m\par}",
    )
    .unwrap()
    .document;
    assert_eq!(document.metadata.title.as_deref(), Some("m"));
    assert_eq!(document.metadata.authors, ["m"]);
    assert_eq!(text(paragraphs(&document)[0]), "\u{3bc}");
}
