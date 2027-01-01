use crate::common::csv_text::csv_text;
use crate::common::options::options_for;
use iqleb_core::{convert, IqlebError, OutputFormat};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use zip::write::SimpleFileOptions;

const BASE: usize = 2000;
const BOUND: Duration = Duration::from_secs(2);

const MAIN: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

fn start_tag_with_repeated_attribute(distinct: usize, repeats: usize) -> String {
    let mut attributes = String::new();
    for index in 0..distinct {
        attributes.push_str(&format!(" k{index}=\"\""));
    }
    let last = format!(" k{}=\"\"", distinct - 1);
    attributes.push_str(&last.repeat(repeats));
    attributes
}

fn zip_of(dir: &Path, name: &str, parts: &[(&str, String)]) -> PathBuf {
    let path = dir.join(name);
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for (entry, body) in parts {
        zip.start_file(*entry, options).unwrap();
        zip.write_all(body.as_bytes()).unwrap();
    }
    zip.finish().unwrap();
    path
}

fn xlsx(dir: &Path, rels: &str, styles: &str, workbook_pr: &str) -> PathBuf {
    let sheet = format!(
        r#"<worksheet xmlns="{MAIN}"><sheetData><row r="1"><c r="A1" t="inlineStr"><is><t>a</t></is></c></row><row r="2"><c r="A2" s="0"><v>1</v></c></row></sheetData></worksheet>"#
    );
    let workbook = format!(
        r#"<workbook xmlns="{MAIN}" xmlns:r="{REL}">{workbook_pr}<sheets><sheet name="S" sheetId="1" r:id="rId1"/></sheets></workbook>"#
    );
    let root_rels = format!(
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{REL}/officeDocument" Target="xl/workbook.xml"/></Relationships>"#
    );
    zip_of(
        dir,
        "walk.xlsx",
        &[
            ("_rels/.rels", root_rels),
            ("xl/workbook.xml", workbook),
            ("xl/_rels/workbook.xml.rels", rels.to_owned()),
            ("xl/styles.xml", styles.to_owned()),
            ("xl/worksheets/sheet1.xml", sheet),
        ],
    )
}

fn plain_rels(extra: &str) -> String {
    format!(
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{REL}/worksheet" Target="worksheets/sheet1.xml"{extra}/></Relationships>"#
    )
}

fn plain_styles(extra: &str) -> String {
    format!(
        r#"<styleSheet xmlns="{MAIN}"><numFmts count="1"><numFmt numFmtId="200" {extra}/></numFmts><cellXfs count="1"><xf numFmtId="200"/></cellXfs></styleSheet>"#
    )
}

fn ods(dir: &Path, extra: &str) -> PathBuf {
    let manifest = format!(
        r#"<manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0"><manifest:file-entry manifest:full-path="/" manifest:media-type="application/vnd.oasis.opendocument.spreadsheet"/><manifest:file-entry manifest:full-path="content.xmlx"{extra}></manifest:file-entry></manifest:manifest>"#
    );
    ods_with(dir, manifest)
}

fn ods_with(dir: &Path, manifest: String) -> PathBuf {
    let content = r#"<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" office:version="1.2"><office:body><office:spreadsheet><table:table table:name="S"><table:table-row><table:table-cell office:value-type="string"><text:p>a</text:p></table:table-cell></table:table-row></table:table></office:spreadsheet></office:body></office:document-content>"#;
    zip_of(
        dir,
        "walk.ods",
        &[
            (
                "mimetype",
                "application/vnd.oasis.opendocument.spreadsheet".to_owned(),
            ),
            ("META-INF/manifest.xml", manifest),
            ("content.xml", content.to_owned()),
        ],
    )
}

fn seconds_to_convert(input: &Path) -> Duration {
    let output = input.with_extension("csv");
    let started = Instant::now();
    let _ = convert(input, &output, &options_for(OutputFormat::Csv), |_| {});
    started.elapsed()
}

fn assert_linear(build: impl Fn(&Path, &str) -> PathBuf) {
    for scale in [1, 8] {
        let dir = tempfile::tempdir().unwrap();
        let n = BASE * scale;
        let input = build(dir.path(), &start_tag_with_repeated_attribute(n, 10 * n));
        let elapsed = seconds_to_convert(&input);
        assert!(elapsed < BOUND, "{n} names took {elapsed:?}");
    }
}

#[test]
fn a_relationship_tag_with_repeated_attribute_names_finishes_within_the_bound() {
    assert_linear(|dir, extra| xlsx(dir, &plain_rels(extra), &plain_styles(""), ""));
}

#[test]
fn a_relationship_tag_without_an_id_and_with_repeated_attribute_names_finishes_within_the_bound() {
    assert_linear(|dir, extra| {
        let rels = format!(
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Type="{REL}/worksheet" Target="worksheets/sheet1.xml"{extra}/></Relationships>"#
        );
        xlsx(dir, &rels, &plain_styles(""), "")
    });
}

#[test]
fn a_number_format_tag_with_repeated_attribute_names_finishes_within_the_bound() {
    assert_linear(|dir, extra| xlsx(dir, &plain_rels(""), &plain_styles(extra), ""));
}

#[test]
fn a_workbook_properties_tag_with_repeated_attribute_names_finishes_within_the_bound() {
    assert_linear(|dir, extra| {
        xlsx(
            dir,
            &plain_rels(""),
            &plain_styles(""),
            &format!("<workbookPr{extra}/>"),
        )
    });
}

#[test]
fn an_ods_manifest_entry_with_repeated_attribute_names_finishes_within_the_bound() {
    assert_linear(ods);
}

fn converts(rels_tag: &str) -> bool {
    let dir = tempfile::tempdir().unwrap();
    let rels = format!(
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{rels_tag}</Relationships>"#
    );
    let input = xlsx(dir.path(), &rels, &plain_styles(""), "");
    csv_text(&input).is_ok()
}

#[test]
fn a_relationship_without_a_repeated_attribute_converts() {
    let tag = format!(
        r#"<Relationship Id="rId1" Type="{REL}/worksheet" Target="worksheets/sheet1.xml"/>"#
    );
    assert!(converts(&tag));
}

#[test]
fn a_relationship_that_repeats_its_type_is_not_read_as_a_worksheet() {
    let worksheet_then_chart = format!(
        r#"<Relationship Id="rId1" Type="{REL}/worksheet" Type="{REL}/chartsheet" Target="worksheets/sheet1.xml"/>"#
    );
    let chart_then_worksheet = format!(
        r#"<Relationship Id="rId1" Type="{REL}/chartsheet" Type="{REL}/worksheet" Target="worksheets/sheet1.xml"/>"#
    );
    assert!(!converts(&worksheet_then_chart));
    assert!(!converts(&chart_then_worksheet));
}

#[test]
fn a_relationship_that_repeats_its_id_is_not_resolved() {
    let tag = format!(
        r#"<Relationship Id="rId1" Id="rId2" Type="{REL}/worksheet" Target="worksheets/sheet1.xml"/>"#
    );
    assert!(!converts(&tag));
}

#[test]
fn a_relationship_that_repeats_an_unrelated_attribute_still_resolves() {
    let tag = format!(
        r#"<Relationship Id="rId1" Type="{REL}/worksheet" Target="worksheets/sheet1.xml" extra="" extra=""/>"#
    );
    assert!(converts(&tag));
}

#[test]
fn an_ods_manifest_entry_that_repeats_its_full_path_is_judged_by_the_first() {
    let dir = tempfile::tempdir().unwrap();
    let manifest = r#"<manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0"><manifest:file-entry manifest:full-path="content.xmlx" manifest:full-path="content.xml"><manifest:encryption-data manifest:checksum-type="SHA1/1K" manifest:checksum="AAAA"/></manifest:file-entry></manifest:manifest>"#;
    let input = ods_with(dir.path(), manifest.to_owned());
    let error = csv_text(&input).unwrap_err();
    assert!(!matches!(
        error,
        IqlebError::DocumentRefused {
            code: "encrypted",
            ..
        }
    ));
}
