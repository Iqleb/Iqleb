use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use iqleb_core::rich_content::{
    read_docx, read_markdown, write_docx, write_markdown, Document, DocumentBlock, DocumentSection,
    ListItem, Paragraph, Run,
};
use zip::ZipArchive;

const LIST_WARNING: &str =
    "List structure is not represented; item paragraphs are retained in flow order.";

fn written(markdown: &str) -> (tempfile::TempDir, PathBuf, Document) {
    let directory = tempfile::tempdir().expect("test output directory");
    let output = directory.path().join("numbered.docx");
    let document = read_markdown(markdown).expect("read markdown").document;
    write_docx(&document, &output).expect("write docx");
    (directory, output, document)
}

fn part(path: &Path, name: &str) -> Option<String> {
    let mut archive =
        ZipArchive::new(fs::File::open(path).expect("open package")).expect("ZIP package");
    let mut xml = String::new();
    archive
        .by_name(name)
        .ok()?
        .read_to_string(&mut xml)
        .expect("UTF-8 part");
    Some(xml)
}

fn outline(document: &Document) -> Vec<String> {
    document.sections[0]
        .blocks
        .iter()
        .map(|block| {
            let DocumentBlock::Paragraph(paragraph) = block else {
                return "other".to_owned();
            };
            let text: String = paragraph.runs.iter().map(|run| run.text.as_str()).collect();
            match &paragraph.list {
                Some(item) => format!(
                    "L{} {} {text}",
                    item.level,
                    item.number
                        .map_or("-".to_owned(), |number| number.to_string())
                ),
                None => format!("P {text}"),
            }
        })
        .collect()
}

fn round_trip(markdown: &str) -> (Vec<String>, Vec<String>) {
    let (_directory, output, source) = written(markdown);
    let reopened = read_docx(&output).expect("reopen").document;
    (outline(&source), outline(&reopened))
}

fn list_paragraph(level: u8, number: Option<u32>, text: &str) -> Paragraph {
    Paragraph {
        list: Some(ListItem {
            level,
            number,
            marker: number.map_or("•".to_owned(), |number| format!("{number}.")),
        }),
        runs: vec![Run {
            text: text.to_owned(),
            ..Run::default()
        }],
        ..Paragraph::default()
    }
}

fn write_model(
    paragraphs: Vec<Paragraph>,
) -> Result<PathBuf, iqleb_core::rich_content::DocxWriteError> {
    let document = Document {
        sections: vec![DocumentSection {
            blocks: paragraphs
                .into_iter()
                .map(DocumentBlock::Paragraph)
                .collect(),
            ..DocumentSection::default()
        }],
        ..Document::default()
    };
    let directory = tempfile::tempdir().expect("test output directory").keep();
    let output = directory.join("model.docx");
    write_docx(&document, &output)?;
    Ok(output)
}

fn nested(depth: usize) -> String {
    (0..depth)
        .map(|level| format!("{}- l{}\n", "  ".repeat(level), level + 1))
        .collect()
}

#[test]
fn bullets_get_a_numbering_part_numpr_and_registration() {
    let (_directory, output, _) = written("- a\n- b\n");
    let numbering = part(&output, "word/numbering.xml").expect("numbering part");
    assert_eq!(numbering.matches("<w:abstractNum ").count(), 1);
    assert_eq!(numbering.matches("<w:lvl ").count(), 9);
    assert_eq!(numbering.matches("w:numFmt w:val=\"bullet\"").count(), 9);
    assert_eq!(numbering.matches("<w:num ").count(), 1);
    let body = part(&output, "word/document.xml").unwrap();
    assert_eq!(
        body.matches("<w:numPr><w:ilvl w:val=\"0\"/><w:numId w:val=\"1\"/></w:numPr>")
            .count(),
        2
    );
    assert!(part(&output, "[Content_Types].xml").unwrap().contains(
        "<Override PartName=\"/word/numbering.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.numbering+xml\"/>"
    ));
    assert!(part(&output, "word/_rels/document.xml.rels")
        .unwrap()
        .contains("/numbering\" Target=\"numbering.xml\""));
}

#[test]
fn an_ordered_list_keeps_its_start_number() {
    let (_directory, output, _) = written("5. a\n6. b\n");
    let numbering = part(&output, "word/numbering.xml").expect("numbering part");
    assert_eq!(numbering.matches("w:numFmt w:val=\"decimal\"").count(), 9);
    assert!(numbering
        .contains("<w:lvlOverride w:ilvl=\"0\"><w:startOverride w:val=\"5\"/></w:lvlOverride>"));
    let body = part(&output, "word/document.xml").unwrap();
    assert_eq!(body.matches("<w:numId w:val=\"1\"/>").count(), 2);
}

#[test]
fn each_ordered_list_gets_its_own_definition_and_bullets_share_one() {
    let (_directory, output, _) = written("1. a\n2. b\n\n- x\n\n- y\n\n1. c\n");
    let numbering = part(&output, "word/numbering.xml").unwrap();
    assert_eq!(numbering.matches("<w:abstractNum ").count(), 2);
    assert_eq!(numbering.matches("<w:num ").count(), 3);
    let body = part(&output, "word/document.xml").unwrap();
    let ids: Vec<&str> = body
        .split("<w:numId w:val=\"")
        .skip(1)
        .map(|rest| rest.split('"').next().unwrap())
        .collect();
    assert_eq!(ids, ["1", "1", "2", "2", "3"]);
}

#[test]
fn nesting_uses_the_item_level_and_the_parent_numbering_continues() {
    let (_directory, output, _) = written("1. a\n   - b\n     1. c\n2. d\n");
    let body = part(&output, "word/document.xml").unwrap();
    let pairs: Vec<(String, String)> = body
        .split("<w:ilvl w:val=\"")
        .skip(1)
        .map(|rest| {
            let level = rest.split('"').next().unwrap().to_owned();
            let id = rest
                .split("<w:numId w:val=\"")
                .nth(1)
                .unwrap()
                .split('"')
                .next()
                .unwrap()
                .to_owned();
            (level, id)
        })
        .collect();
    let expected = [("0", "1"), ("1", "2"), ("2", "3"), ("0", "1")];
    assert_eq!(
        pairs,
        expected.map(|(level, id)| (level.to_owned(), id.to_owned()))
    );
}

#[test]
fn the_style_precedes_numpr_and_tight_spacing_is_kept() {
    let (_directory, output, _) = written("- a\n- b\n\nafter\n");
    let body = part(&output, "word/document.xml").unwrap();
    assert!(body.contains("<w:pPr><w:pStyle w:val=\"IqlebParagraphStyle1\"/><w:numPr>"));
    let (_loose_directory, loose, _) = written("- a\n\n- b\n");
    let body = part(&loose, "word/document.xml").unwrap();
    assert!(body.contains("<w:pPr><w:numPr>"));
    assert!(!body.contains("<w:pStyle"));
}

#[test]
fn a_document_without_lists_has_no_numbering_part() {
    let (_directory, output, _) = written("# Title\n\ntext\n");
    assert!(part(&output, "word/numbering.xml").is_none());
    assert!(!part(&output, "[Content_Types].xml")
        .unwrap()
        .contains("numbering"));
    assert!(!part(&output, "word/_rels/document.xml.rels")
        .unwrap()
        .contains("numbering"));
}

#[test]
fn writing_twice_gives_identical_bytes() {
    let markdown = "1. a\n   - b\n2. c\n\n- d\n\n3) e\n";
    let (_first_directory, first, _) = written(markdown);
    let (_second_directory, second, _) = written(markdown);
    let (first, second) = (fs::read(first).unwrap(), fs::read(second).unwrap());
    assert_eq!(first, second);
}

#[test]
fn the_list_warning_is_gone_when_the_structure_is_represented() {
    for markdown in ["- a\n- b\n", "1. a\n   - b\n", "- [x] a\n", "> - a\n"] {
        let document = read_markdown(markdown).unwrap().document;
        assert!(
            document
                .diagnostics
                .iter()
                .all(|diagnostic| diagnostic.construct != "list"),
            "{markdown:?}: {:?}",
            document.diagnostics
        );
    }
}

#[test]
fn nine_levels_are_represented_and_the_tenth_is_named_as_lost() {
    let nine = read_markdown(&nested(9)).unwrap().document;
    assert!(nine.diagnostics.iter().all(|d| d.construct != "list"));
    let ten = read_markdown(&nested(10)).unwrap().document;
    let lost: Vec<_> = ten
        .diagnostics
        .iter()
        .filter(|d| d.construct == "list")
        .collect();
    assert_eq!(lost.len(), 1);
    assert_ne!(lost[0].message, LIST_WARNING);
    assert!(lost[0].message.contains("9 levels"));
    let eleven = read_markdown(&nested(11)).unwrap().document;
    assert_eq!(
        eleven
            .diagnostics
            .iter()
            .filter(|d| d.construct == "list")
            .count(),
        1
    );
}

#[test]
fn a_list_item_that_opens_with_a_table_keeps_its_marker() {
    for (markdown, expected) in [
        (
            "- | a | b |\n  | - | - |\n  | 1 | 2 |\n- next\n",
            vec!["L0 - ", "other", "L0 - next"],
        ),
        (
            "3. | a | b |\n   | - | - |\n   | 1 | 2 |\n4. next\n",
            vec!["L0 3 ", "other", "L0 4 next"],
        ),
    ] {
        let document = read_markdown(markdown).unwrap().document;
        assert!(
            document.diagnostics.iter().all(|d| d.construct != "list"),
            "{markdown:?}"
        );
        assert_eq!(outline(&document), expected, "{markdown:?}");
        let (_directory, output, _) = written(markdown);
        let reopened = read_docx(&output).unwrap().document;
        assert_eq!(outline(&reopened), expected, "reopened {markdown:?}");
    }
}

#[test]
fn a_list_item_that_opens_with_a_heading_keeps_its_marker() {
    let document = read_markdown("- ## Heading\n- b\n").unwrap().document;
    assert!(document.diagnostics.iter().all(|d| d.construct != "list"));
}

#[test]
fn round_trip_bullets_ordered_nested_and_loose() {
    let cases: [(&str, &[&str]); 8] = [
        ("- a\n- b\n- c\n", &["L0 - a", "L0 - b", "L0 - c"]),
        ("5. a\n6. b\n7. c\n", &["L0 5 a", "L0 6 b", "L0 7 c"]),
        (
            "- a\n  1. b\n     - c\n  2. d\n- e\n",
            &["L0 - a", "L1 1 b", "L2 - c", "L1 2 d", "L0 - e"],
        ),
        (
            "- a\n\n- b\n\n1. c\n\n2. d\n",
            &["L0 - a", "L0 - b", "L0 1 c", "L0 2 d"],
        ),
        ("> - a\n> - b\n", &["L0 - a", "L0 - b"]),
        (
            "1. Run:\n   ```\n   make\n   ```\n2. Done.\n",
            &["L0 1 Run:", "P make", "L0 2 Done."],
        ),
        ("- a\n-\n- c\n", &["L0 - a", "L0 - ", "L0 - c"]),
        (
            "- [x] done\n- [ ] todo\n",
            &["L0 - [x] done", "L0 - [ ] todo"],
        ),
    ];
    for (markdown, expected) in cases {
        let (source, reopened) = round_trip(markdown);
        assert_eq!(source, expected, "source {markdown:?}");
        assert_eq!(reopened, expected, "reopened {markdown:?}");
    }
}

#[test]
fn round_trip_item_with_several_paragraphs_keeps_content_in_order() {
    let (source, reopened) = round_trip("- a\n\n  second\n- b\n");
    let expected = ["L0 - a", "P second", "L0 - b"];
    assert_eq!(source, expected);
    assert_eq!(reopened, expected);
}

#[test]
fn round_trip_ten_levels_clamps_the_tenth_to_the_ninth() {
    let (source, reopened) = round_trip(&nested(10));
    let expected: Vec<String> = (0..10)
        .map(|index| format!("L{} - l{}", index.min(8), index + 1))
        .collect();
    assert_eq!(source, expected);
    assert_eq!(reopened, expected);
}

#[test]
fn round_trip_gives_the_same_markdown_list_structure() {
    let markdown = "1. a\n   - b\n   - c\n2. d\n";
    let (_directory, output, source) = written(markdown);
    let reopened = read_docx(&output).unwrap().document;
    let again = |document: &Document| {
        outline(
            &read_markdown(&write_markdown(document).unwrap().markdown)
                .unwrap()
                .document,
        )
    };
    assert_eq!(again(&reopened), again(&source));
    assert_eq!(again(&source), ["L0 1 a", "L1 - b", "L1 - c", "L0 2 d"]);
}

#[test]
fn the_ninth_level_and_deeper_model_levels_write_ilvl_eight() {
    for level in [8u8, 9, 10] {
        let output = write_model(vec![list_paragraph(level, None, "x")]).unwrap();
        let body = part(&output, "word/document.xml").unwrap();
        assert!(body.contains("<w:ilvl w:val=\"8\"/>"), "level {level}");
    }
    let output = write_model(vec![list_paragraph(7, None, "x")]).unwrap();
    assert!(part(&output, "word/document.xml")
        .unwrap()
        .contains("<w:ilvl w:val=\"7\"/>"));
}

#[test]
fn a_list_number_above_the_schema_limit_is_refused() {
    let at_limit = write_model(vec![list_paragraph(0, Some(2_147_483_647), "x")]).unwrap();
    assert!(part(&at_limit, "word/numbering.xml")
        .unwrap()
        .contains("<w:startOverride w:val=\"2147483647\"/>"));
    assert!(write_model(vec![list_paragraph(0, Some(2_147_483_648), "x")]).is_err());
}

#[test]
fn list_paragraphs_in_a_table_cell_or_header_write_no_numpr() {
    let paragraph = list_paragraph(0, None, "x");
    let document = Document {
        sections: vec![DocumentSection {
            blocks: vec![DocumentBlock::Table(
                iqleb_core::rich_content::SimpleTable {
                    rows: vec![iqleb_core::rich_content::TableRow {
                        cells: vec![iqleb_core::rich_content::TableCell {
                            paragraphs: vec![paragraph],
                        }],
                    }],
                    ..iqleb_core::rich_content::SimpleTable::default()
                },
            )],
            ..DocumentSection::default()
        }],
        ..Document::default()
    };
    let directory = tempfile::tempdir().unwrap();
    let output = directory.path().join("cell.docx");
    write_docx(&document, &output).unwrap();
    assert!(part(&output, "word/numbering.xml").is_none());
    assert!(!part(&output, "word/document.xml")
        .unwrap()
        .contains("numPr"));
}

fn num_ids(markdown: &str) -> Vec<String> {
    let (_directory, output, _) = written(markdown);
    part(&output, "word/document.xml")
        .unwrap()
        .split("<w:numId w:val=\"")
        .skip(1)
        .map(|rest| rest.split('"').next().unwrap().to_owned())
        .collect()
}

#[test]
fn a_sub_list_that_could_continue_an_earlier_one_is_still_its_own_list() {
    assert_eq!(
        num_ids("1. a\n   1. b\n2. c\n\n   2. d\n"),
        ["1", "2", "1", "3"]
    );
}

#[test]
fn a_bullet_list_between_ordered_lists_ends_the_first_one() {
    assert_eq!(num_ids("1. a\n\n- x\n\n2. b\n"), ["1", "2", "3"]);
}

#[test]
fn consecutive_numbers_continue_one_list_and_a_gap_starts_another() {
    assert_eq!(num_ids("1. a\n2. b\n3. c\n"), ["1", "1", "1"]);
    let (_directory, output, _) = written("1. a\n\ntext\n\n3. b\n");
    let numbering = part(&output, "word/numbering.xml").unwrap();
    assert!(numbering.contains("<w:startOverride w:val=\"3\"/>"));
    assert_eq!(numbering.matches("<w:num ").count(), 2);
}

#[test]
fn every_level_has_its_own_indent_and_the_standard_bullet_glyph() {
    let (_directory, output, _) = written("- a\n");
    let numbering = part(&output, "word/numbering.xml").unwrap();
    let levels: Vec<&str> = numbering.split("<w:lvl ").skip(1).collect();
    assert_eq!(levels.len(), 9);
    let glyphs = [
        ("\u{F0B7}", "Symbol"),
        ("o", "Courier New"),
        ("\u{F0A7}", "Wingdings"),
    ];
    for (index, level) in levels.iter().enumerate() {
        let left = 720 * (index + 1);
        assert!(
            level.contains(&format!("<w:ind w:left=\"{left}\" w:hanging=\"360\"/>")),
            "level {index}"
        );
        let (glyph, font) = glyphs[index % 3];
        assert!(
            level.contains(&format!("<w:lvlText w:val=\"{glyph}\"/>")),
            "level {index}"
        );
        assert!(
            level.contains(&format!("w:ascii=\"{font}\"")),
            "level {index}"
        );
        assert!(level.contains(&format!("w:ilvl=\"{index}\"")));
    }
    let (_directory, output, _) = written("1. a\n");
    let numbering = part(&output, "word/numbering.xml").unwrap();
    for index in 0..9 {
        assert!(numbering.contains(&format!("<w:lvlText w:val=\"%{}.\"/>", index + 1)));
    }
}

#[test]
fn the_numbering_relationship_does_not_collide_with_other_relationships() {
    let (_directory, output, _) = written("[link](https://example.com)\n\n- a\n");
    let rels = part(&output, "word/_rels/document.xml.rels").unwrap();
    let ids: Vec<&str> = rels
        .split("Id=\"")
        .skip(1)
        .map(|rest| rest.split('"').next().unwrap())
        .collect();
    let mut unique = ids.clone();
    unique.sort_unstable();
    unique.dedup();
    assert_eq!(ids.len(), 3);
    assert_eq!(unique.len(), ids.len());
}

#[test]
fn bullets_and_ordered_lists_share_one_abstract_definition_each() {
    let (_directory, output, _) = written("1. a\n\n- b\n\n1. c\n");
    let numbering = part(&output, "word/numbering.xml").unwrap();
    assert!(numbering.contains(
        "<w:abstractNum w:abstractNumId=\"0\"><w:multiLevelType w:val=\"hybridMultilevel\"/>"
    ));
    assert!(numbering
        .contains("<w:abstractNum w:abstractNumId=\"1\"><w:multiLevelType w:val=\"multilevel\"/>"));
    assert_eq!(numbering.matches("<w:abstractNum ").count(), 2);
    assert!(numbering.contains("<w:num w:numId=\"1\"><w:abstractNumId w:val=\"1\"/><w:lvlOverride w:ilvl=\"0\"><w:startOverride w:val=\"1\"/></w:lvlOverride></w:num>"));
    assert!(numbering.contains("<w:num w:numId=\"2\"><w:abstractNumId w:val=\"0\"/></w:num>"));
    assert!(numbering.contains("<w:num w:numId=\"3\"><w:abstractNumId w:val=\"1\"/><w:lvlOverride"));
}

#[test]
fn ordered_only_documents_number_their_one_abstract_definition_from_zero() {
    let (_directory, output, _) = written("1. a\n\ntext\n\n1. b\n");
    let numbering = part(&output, "word/numbering.xml").unwrap();
    assert_eq!(numbering.matches("<w:abstractNum ").count(), 1);
    assert!(numbering
        .contains("<w:abstractNum w:abstractNumId=\"0\"><w:multiLevelType w:val=\"multilevel\"/>"));
    assert_eq!(
        numbering.matches("<w:abstractNumId w:val=\"0\"/>").count(),
        2
    );
}

#[test]
fn a_nested_list_starting_above_one_keeps_its_level_and_number() {
    let (_directory, output, source) = written("- a\n\n  3. x\n  4. y\n");
    let numbering = part(&output, "word/numbering.xml").unwrap();
    assert!(numbering
        .contains("<w:lvlOverride w:ilvl=\"1\"><w:startOverride w:val=\"3\"/></w:lvlOverride>"));
    let reopened = read_docx(&output).unwrap().document;
    let expected = ["L0 - a", "L1 3 x", "L1 4 y"];
    assert_eq!(outline(&source), expected);
    assert_eq!(outline(&reopened), expected);
}

#[test]
fn level_definitions_are_left_aligned_and_start_at_one() {
    for markdown in ["- a\n", "1. a\n"] {
        let (_directory, output, _) = written(markdown);
        let numbering = part(&output, "word/numbering.xml").unwrap();
        assert_eq!(numbering.matches("<w:lvlJc w:val=\"left\"/>").count(), 9);
        assert_eq!(numbering.matches("<w:start w:val=\"1\"/>").count(), 9);
        assert_eq!(numbering.matches("<w:lvlJc ").count(), 9);
    }
}

#[test]
fn an_empty_block_dropped_before_a_heading_is_not_a_lost_list_marker() {
    for markdown in [
        "- a\n  ```\n  x\n  ```\n  [](https://example.com)\n  # h\n",
        "#\n\ntext\n",
        "text\n\n---\n\nmore\n",
    ] {
        let document = read_markdown(markdown).unwrap().document;
        assert!(
            document.diagnostics.iter().all(|d| d.construct != "list"),
            "{markdown:?}: {:?}",
            document.diagnostics
        );
    }
}

#[test]
fn twenty_five_thousand_ordered_lists_convert_with_a_small_numbering_part() {
    let markdown: String = (0..25_000)
        .map(|index| format!("1. a{index}\n\np\n\n"))
        .collect();
    let (_directory, output, _) = written(&markdown);
    let numbering = part(&output, "word/numbering.xml").unwrap();
    assert_eq!(numbering.matches("<w:abstractNum ").count(), 1);
    assert_eq!(numbering.matches("<w:num ").count(), 25_000);
    assert!(
        numbering.len() < 25_000 * 170 + 4_000,
        "{}",
        numbering.len()
    );
    let tags = numbering.matches('<').count();
    assert_eq!(tags / 25_000, 6);
    assert!(tags - 25_000 * 6 < 200, "{tags}");
}

#[test]
fn a_list_in_a_second_section_keeps_its_numbering_reference() {
    let document = Document {
        sections: vec![
            DocumentSection {
                blocks: vec![DocumentBlock::Paragraph(list_paragraph(0, None, "a"))],
                ..DocumentSection::default()
            },
            DocumentSection {
                blocks: vec![
                    DocumentBlock::Paragraph(Paragraph::default()),
                    DocumentBlock::Paragraph(list_paragraph(1, Some(4), "b")),
                ],
                ..DocumentSection::default()
            },
        ],
        ..Document::default()
    };
    let directory = tempfile::tempdir().unwrap();
    let output = directory.path().join("sections.docx");
    write_docx(&document, &output).unwrap();
    let body = part(&output, "word/document.xml").unwrap();
    assert_eq!(body.matches("<w:numPr>").count(), 2);
    assert!(body.contains("<w:ilvl w:val=\"1\"/><w:numId w:val=\"2\"/>"));
}

fn marked(level: u8, number: u32, marker: &str) -> Paragraph {
    let mut paragraph = list_paragraph(level, Some(number), "x");
    paragraph.list.as_mut().expect("list item").marker = marker.to_owned();
    paragraph
}

#[test]
fn letter_roman_multi_level_and_literal_markers_are_kept() {
    let markers = [
        (0, 1, "a)"),
        (0, 2, "b)"),
        (1, 1, "(i)"),
        (1, 2, "(ii)"),
        (0, 3, "c)"),
        (0, 9, "ix."),
        (0, 10, "x."),
        (1, 1, "10.1."),
        (1, 2, "10.2."),
        (0, 28, "ab."),
        (0, 29, "<&\""),
        (0, 30, "30."),
    ];
    let items = markers
        .iter()
        .map(|&(level, number, marker)| marked(level, number, marker))
        .collect();
    let output = write_model(items).expect("write docx");
    let reopened = read_docx(&output).expect("reopen").document;
    let kept: Vec<_> = reopened.sections[0]
        .blocks
        .iter()
        .filter_map(|block| match block {
            DocumentBlock::Paragraph(paragraph) => paragraph.list.as_ref(),
            _ => None,
        })
        .map(|item| (item.level, item.number.unwrap_or(0), item.marker.as_str()))
        .collect();
    assert_eq!(kept, markers);
    let numbering = part(&output, "word/numbering.xml").expect("numbering part");
    assert_eq!(numbering.matches("w:val=\"lowerLetter\"").count(), 1);
    assert_eq!(numbering.matches("w:val=\"lowerRoman\"").count(), 2);
    assert!(numbering.contains("<w:lvlText w:val=\"10.%2.\"/>"));
}

#[test]
fn a_number_that_repeats_in_its_marker_counts_up_at_its_last_place() {
    let output = write_model(vec![marked(0, 1, "1.1."), marked(0, 2, "1.2.")]).expect("write docx");
    let numbering = part(&output, "word/numbering.xml").expect("numbering part");
    assert_eq!(numbering.matches("<w:lvlText w:val=\"1.%1.\"/>").count(), 1);
    assert!(!numbering.contains("<w:lvlText w:val=\"%1.1.\"/>"));
}

#[test]
fn a_number_directly_after_a_letter_stays_literal_text() {
    let output = write_model(vec![marked(0, 1, "A1.")]).expect("write docx");
    let numbering = part(&output, "word/numbering.xml").expect("numbering part");
    assert!(numbering.contains("<w:lvlText w:val=\"A1.\"/>"));
}

#[test]
fn a_character_that_xml_cannot_hold_is_left_out_of_the_marker() {
    let output = write_model(vec![marked(0, 1, "\u{1}a)")]).expect("write docx");
    let numbering = part(&output, "word/numbering.xml").expect("numbering part");
    assert!(numbering.contains("<w:lvlText w:val=\"%1)\"/>"));
}
