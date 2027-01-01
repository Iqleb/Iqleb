use crate::common::options::options_for;
use std::fs::File;
use std::io::Write;
use std::path::PathBuf;

use iqleb_core::{convert_to_writer, OutputFormat};
use tempfile::TempDir;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

const MAIN: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const LIMIT: usize = 32;

fn nested(tag: &str, depth: usize) -> String {
    format!("<{tag}>").repeat(depth) + &format!("</{tag}>").repeat(depth)
}

fn unclosed(tag: &str, depth: usize) -> String {
    format!("<{tag}>").repeat(depth)
}

fn sheet_with(before_data: &str, row_tail: &str) -> String {
    format!(
        "<worksheet xmlns=\"{MAIN}\">{before_data}<sheetData><row r=\"1\"><c r=\"A1\" t=\"inlineStr\"><is><t>hello</t></is></c>{row_tail}</row></sheetData></worksheet>"
    )
}

fn shared_string_sheet() -> String {
    format!(
        "<worksheet xmlns=\"{MAIN}\"><sheetData><row r=\"1\"><c r=\"A1\" t=\"s\"><v>0</v></c></row></sheetData></worksheet>"
    )
}

fn workbook(attributes: &str, extra: &str) -> String {
    format!(
        "<workbook xmlns=\"{MAIN}\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><workbookPr{attributes}/><sheets><sheet name=\"Sheet1\" sheetId=\"1\" r:id=\"rId1\"/></sheets>{extra}</workbook>"
    )
}

fn xlsx(sheet: &str, extra_parts: &[(&str, String)]) -> (TempDir, PathBuf) {
    xlsx_with_rels(sheet, &workbook_relationships(0), extra_parts)
}

const DUPLICATED_WORKBOOK_RELS: &str = "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet\" Target=\"worksheets/sheet1.xml\"/><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet\" Target=\"worksheets/sheet1.xml\"/></Relationships>";

fn xlsx_with_rels(
    sheet: &str,
    workbook_rels: &str,
    extra_parts: &[(&str, String)],
) -> (TempDir, PathBuf) {
    let mut parts = vec![
        (
            "[Content_Types].xml",
            "<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"xml\" ContentType=\"application/xml\"/></Types>".to_owned(),
        ),
        (
            "_rels/.rels",
            "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"xl/workbook.xml\"/></Relationships>".to_owned(),
        ),
        ("xl/workbook.xml", workbook("", "")),
        (
            "xl/_rels/workbook.xml.rels",
            workbook_rels.to_owned(),
        ),
        ("xl/worksheets/sheet1.xml", sheet.to_owned()),
    ];
    parts.extend(extra_parts.iter().map(|(name, text)| (*name, text.clone())));
    package(&parts)
}

fn convert(path: &std::path::Path) -> Result<String, String> {
    let mut bytes = Vec::new();
    let options = options_for(OutputFormat::Csv);
    convert_to_writer(path, &options, &mut bytes, |_| {}).map_err(|error| error.to_string())?;
    Ok(String::from_utf8(bytes).expect("UTF-8 CSV"))
}

fn assert_names_depth(message: &str, part: &str) {
    let refusal = format!(
        "{part}: XML element depth is {}, above the {LIMIT} limit",
        LIMIT + 1
    );
    assert!(message.contains(&refusal), "{part}: {message}");
}

fn assert_converts(sheet: &str, extra_parts: &[(&str, String)], expected: &str) {
    let (_temp, path) = xlsx(sheet, extra_parts);
    assert_eq!(convert(&path).expect("converts").trim(), expected);
}

fn assert_refused(sheet: &str, extra_parts: &[(&str, String)], part: &str) {
    let (_temp, path) = xlsx(sheet, extra_parts);
    let message = convert(&path).expect_err("refused");
    assert_names_depth(&message, part);
    assert!(message.contains(&file_name(&path)), "{message}");
}

fn file_name(path: &std::path::Path) -> String {
    path.file_name()
        .expect("file name")
        .to_string_lossy()
        .into_owned()
}

#[test]
fn an_ignored_element_nested_to_the_limit_converts() {
    let skipped = format!("<extLst>{}</extLst>", nested("a", LIMIT - 2));
    assert_converts(&sheet_with(&skipped, ""), &[], "hello");
}

#[test]
fn an_ignored_element_nested_one_past_the_limit_is_refused() {
    let skipped = format!("<extLst>{}</extLst>", nested("a", LIMIT - 1));
    assert_refused(&sheet_with(&skipped, ""), &[], "xl/worksheets/sheet1.xml");
}

#[test]
fn an_ignored_element_left_open_past_the_limit_is_refused_by_depth() {
    let skipped = format!("<extLst>{}", unclosed("a", 1000));
    let sheet = format!("<worksheet xmlns=\"{MAIN}\"><sheetData/>{skipped}");
    assert_refused(&sheet, &[], "xl/worksheets/sheet1.xml");
}

#[test]
fn an_ignored_element_left_open_within_the_limit_is_still_a_truncated_sheet() {
    let sheet = format!(
        "<worksheet xmlns=\"{MAIN}\"><sheetData/><extLst>{}",
        unclosed("a", 3)
    );
    let (_temp, path) = xlsx(&sheet, &[]);
    let message = convert(&path).expect_err("truncated");
    assert!(!message.contains("XML element depth"), "{message}");
}

#[test]
fn nesting_inside_the_row_data_counts_toward_the_limit() {
    let at_limit = nested("a", LIMIT - 3);
    assert_converts(&sheet_with("", &at_limit), &[], "hello");
    let past_limit = nested("a", LIMIT - 2);
    assert_refused(
        &sheet_with("", &past_limit),
        &[],
        "xl/worksheets/sheet1.xml",
    );
}

#[test]
fn nesting_inside_a_cell_counts_toward_the_limit() {
    let cell = |depth: usize| {
        format!(
            "<worksheet xmlns=\"{MAIN}\"><sheetData><row r=\"1\"><c r=\"A1\"><extLst>{}</extLst><v>7</v></c></row></sheetData></worksheet>",
            nested("a", depth)
        )
    };
    assert_converts(&cell(LIMIT - 5), &[], "7");
    assert_refused(&cell(LIMIT - 4), &[], "xl/worksheets/sheet1.xml");
}

#[test]
fn self_closing_elements_never_count() {
    let flat = format!("<extLst>{}</extLst>", "<a/>".repeat(10_000));
    assert_converts(&sheet_with(&flat, ""), &[], "hello");
    let at_limit = format!("<extLst>{}</extLst>", nested("a", LIMIT - 3) + "<b/>");
    assert_converts(&sheet_with(&at_limit, ""), &[], "hello");
}

#[test]
fn sibling_elements_reuse_the_same_depth() {
    let siblings = format!("<extLst>{}</extLst>", nested("a", LIMIT - 2).repeat(100));
    assert_converts(&sheet_with(&siblings, ""), &[], "hello");
}

#[test]
fn comments_cdata_and_processing_instructions_never_count() {
    let noise = format!(
        "<extLst><!--{}--><![CDATA[{}]]><?pi {}?>{}</extLst>",
        "<a>".repeat(100),
        "<a>".repeat(100),
        "<a>".repeat(100),
        nested("a", LIMIT - 2)
    );
    assert_converts(&sheet_with(&noise, ""), &[], "hello");
}

#[test]
fn prefixed_elements_count_like_plain_ones() {
    let skipped = format!(
        "<extLst xmlns:x=\"urn:x\">{}</extLst>",
        nested("x:a", LIMIT - 1)
    );
    assert_refused(&sheet_with(&skipped, ""), &[], "xl/worksheets/sheet1.xml");
}

#[test]
fn a_mismatched_end_tag_is_still_the_old_sheet_error() {
    let sheet =
        format!("<worksheet xmlns=\"{MAIN}\"><sheetData/><extLst><a></b></extLst></worksheet>");
    let (_temp, path) = xlsx(&sheet, &[]);
    let message = convert(&path).expect_err("malformed");
    assert!(!message.contains("XML element depth"), "{message}");
}

#[test]
fn a_part_named_with_the_depth_sentence_keeps_the_old_result() {
    let (_temp, path) = xlsx(&sheet_with("", ""), &[]);
    let renamed = path.with_file_name("XML element depth is 40, above the 32 limit.xlsx");
    std::fs::rename(&path, &renamed).expect("rename");
    assert_eq!(convert(&renamed).expect("converts").trim(), "hello");
}

#[test]
fn a_valid_sheet_with_trailing_bytes_after_the_root_keeps_the_old_result() {
    let sheet = sheet_with("", "") + "\n<!-- trailing -->\n";
    assert_converts(&sheet, &[], "hello");
}

fn shared_strings(depth: usize) -> String {
    format!(
        "<sst xmlns=\"{MAIN}\" count=\"1\" uniqueCount=\"1\"><si><t>hello</t></si>{}</sst>",
        nested("a", depth)
    )
}

#[test]
fn shared_strings_nested_to_the_limit_convert() {
    let parts = [("xl/sharedStrings.xml", shared_strings(LIMIT - 1))];
    assert_converts(&shared_string_sheet(), &parts, "hello");
}

#[test]
fn shared_strings_nested_one_past_the_limit_are_refused() {
    let parts = [("xl/sharedStrings.xml", shared_strings(LIMIT))];
    assert_refused(&shared_string_sheet(), &parts, "xl/sharedStrings.xml");
}

#[test]
fn shared_strings_left_open_past_the_limit_are_refused_by_depth() {
    let part = format!(
        "<sst xmlns=\"{MAIN}\"><si><t>hello</t></si>{}",
        unclosed("a", 1000)
    );
    assert_refused(
        &shared_string_sheet(),
        &[("xl/sharedStrings.xml", part)],
        "xl/sharedStrings.xml",
    );
}

fn styles(depth: usize) -> String {
    format!(
        "<styleSheet xmlns=\"{MAIN}\"><cellXfs count=\"1\"><xf numFmtId=\"0\"/></cellXfs>{}</styleSheet>",
        nested("a", depth)
    )
}

#[test]
fn styles_nested_to_the_limit_convert() {
    let parts = [("xl/styles.xml", styles(LIMIT - 1))];
    assert_converts(&sheet_with("", ""), &parts, "hello");
}

#[test]
fn styles_nested_one_past_the_limit_are_refused() {
    let parts = [("xl/styles.xml", styles(LIMIT))];
    assert_refused(&sheet_with("", ""), &parts, "xl/styles.xml");
}

#[test]
fn many_inline_string_cells_do_not_accumulate_depth() {
    let cells: String = (1..=500)
        .map(|n| {
            format!("<row r=\"{n}\"><c r=\"A{n}\" t=\"inlineStr\"><is><t>v</t></is></c></row>")
        })
        .collect();
    let sheet = format!("<worksheet xmlns=\"{MAIN}\"><sheetData>{cells}</sheetData></worksheet>");
    let (_temp, path) = xlsx(&sheet, &[]);
    assert_eq!(convert(&path).expect("converts").lines().count(), 500);
}

#[test]
fn nesting_inside_an_inline_string_counts_toward_the_limit() {
    let cell = |depth: usize| {
        format!(
            "<worksheet xmlns=\"{MAIN}\"><sheetData><row r=\"1\"><c r=\"A1\" t=\"inlineStr\"><is><t>hello</t>{}</is></c></row></sheetData></worksheet>",
            nested("a", depth)
        )
    };
    assert_converts(&cell(LIMIT - 5), &[], "hello");
    assert_refused(&cell(LIMIT - 4), &[], "xl/worksheets/sheet1.xml");
    let open = format!(
        "<worksheet xmlns=\"{MAIN}\"><sheetData><row r=\"1\"><c r=\"A1\" t=\"inlineStr\"><is>{}",
        unclosed("a", 1000)
    );
    assert_refused(&open, &[], "xl/worksheets/sheet1.xml");
}

fn workbook_relationships(depth: usize) -> String {
    format!(
        "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet\" Target=\"worksheets/sheet1.xml\"/>{}</Relationships>",
        nested("a", depth)
    )
}

fn replaced_part(part: &str, new: &str) -> (TempDir, PathBuf) {
    rewritten(|name, text| Some((name.into(), if name == part { new.into() } else { text })))
}

fn assert_part_boundary(name: &str, text: impl Fn(usize) -> String, at_limit: usize) {
    let (_temp, path) = replaced_part(name, &text(at_limit));
    assert_eq!(convert(&path).expect("converts").trim(), "hello", "{name}");
    let (_temp, path) = replaced_part(name, &text(at_limit + 1));
    let message = convert(&path).expect_err("refused");
    assert_names_depth(&message, name);
    assert!(message.contains(&file_name(&path)), "{name}: {message}");
    let (_temp, path) = replaced_part(name, &format!("<Relationships>{}", unclosed("a", 1000)));
    let message = convert(&path).expect_err("refused");
    assert_names_depth(&message, name);
}

#[test]
fn the_workbook_relationships_part_is_depth_checked() {
    assert_part_boundary(
        "xl/_rels/workbook.xml.rels",
        workbook_relationships,
        LIMIT - 1,
    );
}

#[test]
fn the_package_relationships_part_is_depth_checked() {
    let text = |depth: usize| {
        format!(
            "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"xl/workbook.xml\"/>{}</Relationships>",
            nested("a", depth)
        )
    };
    assert_part_boundary("_rels/.rels", text, LIMIT - 1);
}

#[test]
fn the_content_types_part_is_depth_checked() {
    let text = |depth: usize| {
        format!(
            "<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"xml\" ContentType=\"application/xml\"/>{}</Types>",
            nested("a", depth)
        )
    };
    assert_part_boundary("[Content_Types].xml", text, LIMIT - 1);
}

#[test]
fn the_workbook_part_is_depth_checked() {
    let text = |depth: usize| workbook("", &nested("a", depth));
    assert_part_boundary("xl/workbook.xml", text, LIMIT - 1);
}

fn chain_with_empty_siblings(levels: usize) -> String {
    "<a><b/><b/>".repeat(levels) + &"</a>".repeat(levels)
}

#[test]
fn self_closing_siblings_never_lower_the_depth_of_a_chain() {
    let at_limit = format!("<extLst>{}</extLst>", chain_with_empty_siblings(LIMIT - 2));
    assert_converts(&sheet_with(&at_limit, ""), &[], "hello");
    let past_limit = format!("<extLst>{}</extLst>", chain_with_empty_siblings(LIMIT - 1));
    assert_refused(
        &sheet_with(&past_limit, ""),
        &[],
        "xl/worksheets/sheet1.xml",
    );
}

fn rewritten(edit: impl Fn(&str, String) -> Option<(String, String)>) -> (TempDir, PathBuf) {
    let (temp, path) = xlsx(&sheet_with("", ""), &[]);
    let rebuilt = temp.path().join("rewritten.xlsx");
    let mut zip = ZipWriter::new(File::create(&rebuilt).expect("create workbook"));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let mut source = zip::ZipArchive::new(File::open(&path).expect("open")).expect("archive");
    for index in 0..source.len() {
        let mut entry = source.by_index(index).expect("entry");
        let name = entry.name().expect("entry name").into_owned();
        let mut text = String::new();
        std::io::Read::read_to_string(&mut entry, &mut text).expect("read");
        if let Some((name, text)) = edit(&name, text) {
            zip.start_file(&name, options).expect("start");
            zip.write_all(text.as_bytes()).expect("write");
        }
    }
    zip.finish().expect("finish");
    (temp, rebuilt)
}

#[test]
fn a_part_stored_under_another_letter_case_is_depth_checked() {
    let renamed = |depth: usize| {
        rewritten(|name, text| {
            if name == "xl/_rels/workbook.xml.rels" {
                Some((
                    "XL/_rels/Workbook.xml.rels".into(),
                    workbook_relationships(depth),
                ))
            } else {
                Some((name.into(), text))
            }
        })
    };
    let (_temp, path) = renamed(LIMIT - 1);
    assert_eq!(convert(&path).expect("converts").trim(), "hello");
    let (_temp, path) = renamed(LIMIT);
    let message = convert(&path).expect_err("refused");
    assert_names_depth(&message, "xl/_rels/workbook.xml.rels");
}

#[test]
fn the_default_workbook_part_is_depth_checked_when_the_package_names_none() {
    let without_package_relationships = |depth: usize| {
        rewritten(|name, text| match name {
            "_rels/.rels" => None,
            "xl/workbook.xml" => Some((name.into(), workbook("", &nested("a", depth)))),
            _ => Some((name.into(), text)),
        })
    };
    let (_temp, path) = without_package_relationships(LIMIT - 1);
    assert_eq!(convert(&path).expect("converts").trim(), "hello");
    let (_temp, path) = without_package_relationships(LIMIT);
    let message = convert(&path).expect_err("refused");
    assert_names_depth(&message, "xl/workbook.xml");
}

#[test]
fn the_default_workbook_part_is_depth_checked_when_the_named_one_leaves_the_package() {
    let outside = |depth: usize| {
        rewritten(|name, text| match name {
            "_rels/.rels" => Some((
                name.into(),
                text.replace("xl/workbook.xml", "../../outside.xml"),
            )),
            "xl/workbook.xml" => Some((name.into(), workbook("", &nested("a", depth)))),
            _ => Some((name.into(), text)),
        })
    };
    let (_temp, path) = outside(1);
    let message = convert(&path).expect_err("refused");
    assert!(message.contains("leaves the package"), "{message}");
    assert!(!message.contains("XML element depth"), "{message}");
    let (_temp, path) = outside(LIMIT);
    let message = convert(&path).expect_err("refused");
    assert_names_depth(&message, "xl/workbook.xml");
}

fn package(parts: &[(&str, String)]) -> (TempDir, PathBuf) {
    let temp = tempfile::tempdir().expect("fixture directory");
    let path = temp.path().join("input.xlsx");
    let mut zip = ZipWriter::new(File::create(&path).expect("create workbook"));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (name, text) in parts {
        zip.start_file(*name, options).expect("start part");
        zip.write_all(text.as_bytes()).expect("write part");
    }
    zip.finish().expect("finish workbook");
    (temp, path)
}

const RELATIONSHIPS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const OFFICE: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

fn rooted_package(workbook_relationships_depth: usize) -> (TempDir, PathBuf) {
    package(&[
        (
            "_rels/.rels",
            format!(
                "<Relationships xmlns=\"{RELATIONSHIPS}\"><Relationship Id=\"rId1\" Type=\"{OFFICE}/officeDocument\" Target=\"workbook.xml\"/></Relationships>"
            ),
        ),
        ("workbook.xml", workbook("", "")),
        (
            "_rels/workbook.xml.rels",
            format!(
                "<Relationships xmlns=\"{RELATIONSHIPS}\"><Relationship Id=\"rId1\" Type=\"{OFFICE}/worksheet\" Target=\"worksheets/sheet1.xml\"/>{}</Relationships>",
                nested("a", workbook_relationships_depth)
            ),
        ),
        ("worksheets/sheet1.xml", sheet_with("", "")),
    ])
}

#[test]
fn a_workbook_part_at_the_package_root_has_its_relationships_part_depth_checked() {
    let (_temp, path) = rooted_package(LIMIT - 1);
    assert_eq!(convert(&path).expect("converts").trim(), "hello");
    let (_temp, path) = rooted_package(LIMIT);
    let message = convert(&path).expect_err("refused");
    assert_names_depth(&message, "_rels/workbook.xml.rels");
}

#[test]
fn the_sheet_listing_refuses_a_part_one_past_the_limit() {
    let (_temp, path) = replaced_part("xl/workbook.xml", &workbook("", &nested("a", LIMIT)));
    let message = iqleb_core::sheets(&path).expect_err("refused").to_string();
    assert_names_depth(&message, "xl/workbook.xml");
    assert!(message.contains(&file_name(&path)), "{message}");
    let message = iqleb_core::sheet_names(&path)
        .expect_err("refused")
        .to_string();
    assert_names_depth(&message, "xl/workbook.xml");
    let (_temp, path) = replaced_part("xl/workbook.xml", &workbook("", &nested("a", LIMIT - 1)));
    assert_eq!(iqleb_core::sheet_names(&path).expect("lists"), ["Sheet1"]);
}

#[test]
fn the_sheet_listing_refuses_a_shared_strings_part_nothing_references() {
    let strings = format!("<sst xmlns=\"{MAIN}\">{}</sst>", nested("a", LIMIT));
    let (_temp, path) = xlsx(&sheet_with("", ""), &[("xl/sharedStrings.xml", strings)]);
    let message = iqleb_core::sheets(&path).expect_err("refused").to_string();
    assert_names_depth(&message, "xl/sharedStrings.xml");
}

#[test]
fn a_case_colliding_decoy_listed_first_does_not_replace_the_part_the_reader_resolves() {
    let decoy = format!("<sst xmlns=\"{MAIN}\">{}</sst>", nested("a", LIMIT));
    let real = shared_strings(1);
    let (_temp, path) = package(&[
        (
            "[Content_Types].xml",
            "<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"xml\" ContentType=\"application/xml\"/></Types>".to_owned(),
        ),
        (
            "_rels/.rels",
            format!(
                "<Relationships xmlns=\"{RELATIONSHIPS}\"><Relationship Id=\"rId1\" Type=\"{OFFICE}/officeDocument\" Target=\"xl/workbook.xml\"/></Relationships>"
            ),
        ),
        ("xl/workbook.xml", workbook("", "")),
        (
            "xl/_rels/workbook.xml.rels",
            format!(
                "<Relationships xmlns=\"{RELATIONSHIPS}\"><Relationship Id=\"rId1\" Type=\"{OFFICE}/worksheet\" Target=\"worksheets/sheet1.xml\"/><Relationship Id=\"rId2\" Type=\"{OFFICE}/sharedStrings\" Target=\"sharedStrings.xml\"/></Relationships>"
            ),
        ),
        ("xl/worksheets/sheet1.xml", shared_string_sheet()),
        ("XL/SHAREDSTRINGS.XML", decoy),
        ("xl/sharedStrings.xml", real),
    ]);
    assert_eq!(convert(&path).expect("converts").trim(), "hello");
}

#[test]
fn the_sheet_listing_refuses_a_styles_part_nothing_reads_for_a_listing() {
    let styles = format!(
        "<styleSheet xmlns=\"{MAIN}\">{}</styleSheet>",
        nested("a", LIMIT)
    );
    let (_temp, path) = xlsx(&sheet_with("", ""), &[("xl/styles.xml", styles)]);
    let message = iqleb_core::sheets(&path).expect_err("refused").to_string();
    assert_names_depth(&message, "xl/styles.xml");
}

fn fallback_xlsx(sheet: &str, extra_parts: &[(&str, String)]) -> (TempDir, PathBuf) {
    xlsx_with_rels(sheet, DUPLICATED_WORKBOOK_RELS, extra_parts)
}

#[test]
fn the_non_streaming_fallback_converts_a_sheet_nested_to_the_limit() {
    let skipped = format!("<extLst>{}</extLst>", nested("a", LIMIT - 2));
    let (_temp, path) = fallback_xlsx(&sheet_with(&skipped, ""), &[]);
    assert_eq!(convert(&path).expect("converts").trim(), "hello");
}

#[test]
fn the_non_streaming_fallback_refuses_a_sheet_nested_one_past_the_limit() {
    let skipped = format!("<extLst>{}</extLst>", nested("a", LIMIT - 1));
    let (_temp, path) = fallback_xlsx(&sheet_with(&skipped, ""), &[]);
    let message = convert(&path).expect_err("refused");
    assert_names_depth(&message, "xl/worksheets/sheet1.xml");
}

#[test]
fn the_non_streaming_fallback_refuses_a_sheet_relationships_part_one_past_the_limit() {
    let part = "xl/worksheets/_rels/sheet1.xml.rels";
    let (_temp, path) = fallback_xlsx(
        &sheet_with("", ""),
        &[(
            part,
            format!("<Relationships>{}</Relationships>", nested("a", LIMIT)),
        )],
    );
    let message = convert(&path).expect_err("refused");
    assert_names_depth(&message, part);
}
