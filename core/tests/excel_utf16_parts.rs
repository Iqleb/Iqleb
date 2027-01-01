use crate::common::write_file;
use iqleb_core::{convert, inspect, ConvertOptions, OutputFormat};
use std::io::Write;
use std::path::{Path, PathBuf};

const HEADER: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#;
const MAIN: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const SHEET: &str = "xl/worksheets/sheet1.xml";
const ODS_NS: &str = r#"xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0""#;

fn xlsx_parts() -> Vec<(String, String)> {
    let relationships = |body: &str| {
        format!(
            r#"{HEADER}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{body}</Relationships>"#
        )
    };
    vec![
        (
            "[Content_Types].xml".into(),
            format!(
                r#"{HEADER}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="xml" ContentType="application/xml"/></Types>"#
            ),
        ),
        (
            "_rels/.rels".into(),
            relationships(&format!(
                r#"<Relationship Id="rId1" Type="{REL}/officeDocument" Target="xl/workbook.xml"/>"#
            )),
        ),
        (
            "xl/workbook.xml".into(),
            format!(
                r#"{HEADER}<workbook xmlns="{MAIN}" xmlns:r="{REL}"><sheets><sheet name="S1" sheetId="1" r:id="rId1"/></sheets></workbook>"#
            ),
        ),
        (
            "xl/_rels/workbook.xml.rels".into(),
            relationships(&format!(
                r#"<Relationship Id="rId1" Type="{REL}/worksheet" Target="worksheets/sheet1.xml"/><Relationship Id="rId2" Type="{REL}/sharedStrings" Target="sharedStrings.xml"/><Relationship Id="rId3" Type="{REL}/styles" Target="styles.xml"/>"#
            )),
        ),
        (
            "xl/sharedStrings.xml".into(),
            format!(
                r#"{HEADER}<sst xmlns="{MAIN}" count="3" uniqueCount="3"><si><t>id</t></si><si><t>name</t></si><si><t>café 名前 😀</t></si></sst>"#
            ),
        ),
        (
            "xl/styles.xml".into(),
            format!(
                r#"{HEADER}<styleSheet xmlns="{MAIN}"><cellXfs count="1"><xf numFmtId="0"/></cellXfs></styleSheet>"#
            ),
        ),
        (
            SHEET.into(),
            format!(
                r#"{HEADER}<worksheet xmlns="{MAIN}"><sheetData><row r="1"><c r="A1" t="s"><v>0</v></c><c r="B1" t="s"><v>1</v></c></row><row r="2"><c r="A2"><v>1</v></c><c r="B2" t="s"><v>2</v></c></row></sheetData></worksheet>"#
            ),
        ),
    ]
}

fn ods_parts() -> Vec<(String, String)> {
    let cell = |text: &str| {
        format!(
            r#"<table:table-cell office:value-type="string"><text:p>{text}</text:p></table:table-cell>"#
        )
    };
    vec![
        (
            "mimetype".into(),
            "application/vnd.oasis.opendocument.spreadsheet".into(),
        ),
        (
            "META-INF/manifest.xml".into(),
            format!(
                r#"{HEADER}<manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0" manifest:version="1.2"><manifest:file-entry manifest:full-path="content.xml" manifest:media-type="text/xml"/></manifest:manifest>"#
            ),
        ),
        (
            "content.xml".into(),
            format!(
                r#"{HEADER}<office:document-content {ODS_NS} office:version="1.2"><office:body><office:spreadsheet><table:table table:name="S1"><table:table-row>{}{}</table:table-row><table:table-row><table:table-cell office:value-type="float" office:value="1"><text:p>1</text:p></table:table-cell>{}</table:table-row></table:table></office:spreadsheet></office:body></office:document-content>"#,
                cell("id"),
                cell("name"),
                cell("naïve 名前 😀")
            ),
        ),
    ]
}

fn utf16(text: &str, big_endian: bool) -> Vec<u8> {
    let mut bytes = vec![
        if big_endian { 0xFE } else { 0xFF },
        if big_endian { 0xFF } else { 0xFE },
    ];
    for unit in text
        .replace(r#"encoding="UTF-8""#, r#"encoding="UTF-16""#)
        .encode_utf16()
    {
        bytes.extend(if big_endian {
            unit.to_be_bytes()
        } else {
            unit.to_le_bytes()
        });
    }
    bytes
}

fn is_xml(name: &str) -> bool {
    name.ends_with(".xml") || name.ends_with(".rels")
}

fn package(
    dir: &Path,
    name: &str,
    parts: &[(String, String)],
    encode: impl Fn(&str, &str) -> Option<Vec<u8>>,
) -> PathBuf {
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (part, text) in parts {
        zip.start_file(
            part,
            zip::write::SimpleFileOptions::default().compression_level(Some(9)),
        )
        .unwrap();
        zip.write_all(&encode(part, text).unwrap_or_else(|| text.clone().into_bytes()))
            .unwrap();
    }
    write_file(dir, name, zip.finish().unwrap().into_inner())
}

fn csv_of(path: &Path) -> Result<String, String> {
    let output = path.with_extension("out.csv");
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        ..Default::default()
    };
    convert(path, &output, &options, |_| {}).map_err(|error| error.to_string())?;
    Ok(std::fs::read_to_string(output).unwrap())
}

fn columns_of(path: &Path) -> Result<Vec<String>, String> {
    inspect(path, None)
        .map(|info| info.columns.iter().map(|c| c.name.clone()).collect())
        .map_err(|error| error.to_string())
}

fn assert_same_as_utf8(
    dir: &Path,
    label: &str,
    parts: &[(String, String)],
    extension: &str,
    pick: impl Fn(&str) -> bool,
) {
    let baseline = package(dir, &format!("base.{extension}"), parts, |_, _| None);
    let (expected, expected_columns) = (csv_of(&baseline).unwrap(), columns_of(&baseline).unwrap());
    for big_endian in [false, true] {
        let path = package(
            dir,
            &format!("{label}-{big_endian}.{extension}"),
            parts,
            |part, text| (is_xml(part) && pick(part)).then(|| utf16(text, big_endian)),
        );
        assert_eq!(
            csv_of(&path).as_deref(),
            Ok(expected.as_str()),
            "{label} big_endian={big_endian}"
        );
        assert_eq!(
            columns_of(&path),
            Ok(expected_columns.clone()),
            "{label} inspect big_endian={big_endian}"
        );
    }
}

#[test]
fn an_xlsx_with_every_xml_part_in_utf16_converts_like_utf8() {
    let dir = tempfile::tempdir().unwrap();
    assert_same_as_utf8(dir.path(), "all", &xlsx_parts(), "xlsx", |_| true);
}

#[test]
fn an_xlsx_with_one_xml_part_in_utf16_converts_like_utf8() {
    let dir = tempfile::tempdir().unwrap();
    let parts = xlsx_parts();
    for (part, _) in parts.iter().filter(|(part, _)| is_xml(part)) {
        assert_same_as_utf8(
            dir.path(),
            &part.replace('/', "_"),
            &parts,
            "xlsx",
            |name| name == part,
        );
    }
}

#[test]
fn an_ods_with_utf16_xml_parts_converts_like_utf8() {
    let dir = tempfile::tempdir().unwrap();
    let parts = ods_parts();
    assert_same_as_utf8(dir.path(), "all", &parts, "ods", |_| true);
    for (part, _) in parts.iter().filter(|(part, _)| is_xml(part)) {
        assert_same_as_utf8(dir.path(), &part.replace('/', "_"), &parts, "ods", |name| {
            name == part
        });
    }
}

fn malformed(
    dir: &Path,
    extension: &str,
    parts: &[(String, String)],
    part: &str,
    edit: impl Fn(Vec<u8>) -> Vec<u8>,
) -> String {
    let path = package(dir, &format!("bad.{extension}"), parts, |name, text| {
        (name == part).then(|| edit(utf16(text, false)))
    });
    let message = csv_of(&path).expect_err("malformed UTF-16 is refused");
    assert_eq!(columns_of(&path).expect_err("inspect refuses too"), message);
    message
}

#[test]
fn a_malformed_utf16_part_is_refused_naming_utf16_and_the_part() {
    let dir = tempfile::tempdir().unwrap();
    for (extension, parts, part) in [
        ("xlsx", xlsx_parts(), SHEET),
        ("xlsx", xlsx_parts(), "xl/workbook.xml"),
        ("ods", ods_parts(), "content.xml"),
    ] {
        let odd = malformed(dir.path(), extension, &parts, part, |mut bytes| {
            bytes.push(0);
            bytes
        });
        let lone = malformed(dir.path(), extension, &parts, part, |mut bytes| {
            bytes.extend([0x00, 0xD8]);
            bytes
        });
        let bomless = malformed(dir.path(), extension, &parts, part, |bytes| {
            bytes[2..].to_vec()
        });
        for message in [odd, lone, bomless] {
            assert!(
                message.contains(part) && message.contains("UTF-16"),
                "{message}"
            );
            assert!(
                !message.contains("truncated") && !message.contains("invalid utf-8"),
                "{message}"
            );
        }
    }
}

#[test]
fn a_utf16_part_that_decodes_past_the_limit_is_refused_as_a_decompression_bomb() {
    let dir = tempfile::tempdir().unwrap();
    let mut parts = xlsx_parts();
    let sheet = parts.iter_mut().find(|(part, _)| part == SHEET).unwrap();
    sheet.1 = sheet.1.replace(
        "<sheetData>",
        &format!("<sheetData>{}", "名".repeat(40 * 1024 * 1024)),
    );
    let path = package(dir.path(), "bomb.xlsx", &parts, |part, text| {
        (part == SHEET).then(|| utf16(text, false))
    });
    let message = csv_of(&path).expect_err("oversized decode is refused");
    assert!(message.contains("decompress"), "{message}");
}

const TEMP_CHILD: &str = "IQLEB_UTF16_TEMP_CHILD";

fn run_in_child(input: &Path, temp: &Path, unix_file_limit: bool) -> (Vec<String>, String) {
    let test = std::thread::current().name().unwrap().to_string();
    let exe = std::env::current_exe().unwrap();
    let mut command = if unix_file_limit {
        let mut sh = std::process::Command::new("sh");
        sh.args(["-c", "ulimit -f 1; trap '' XFSZ; exec \"$0\" \"$@\""])
            .arg(&exe);
        sh
    } else {
        std::process::Command::new(&exe)
    };
    let output = command
        .args(["--exact", &test, "--include-ignored", "--nocapture"])
        .env(TEMP_CHILD, input)
        .env("TMPDIR", temp)
        .env("TMP", temp)
        .env("TEMP", temp)
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    let messages: Vec<String> = stdout
        .lines()
        .filter_map(|line| line.strip_prefix("CHILD-ERROR:"))
        .map(str::to_owned)
        .collect();
    assert!(!messages.is_empty(), "child printed no error: {stdout}");
    (
        messages,
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

fn child_input() -> Option<PathBuf> {
    std::env::var_os(TEMP_CHILD).map(PathBuf::from)
}

#[test]
fn an_unusable_temp_folder_is_reported_as_a_temp_copy_failure_naming_the_folder() {
    if let Some(input) = child_input() {
        println!("CHILD-ERROR:{}", csv_of(&input).unwrap_err());
        return println!("CHILD-ERROR:{}", columns_of(&input).unwrap_err());
    }
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("no-such-temp-folder");
    for (extension, parts) in [("xlsx", xlsx_parts()), ("ods", ods_parts())] {
        let path = package(
            dir.path(),
            &format!("utf16.{extension}"),
            &parts,
            |part, text| is_xml(part).then(|| utf16(text, false)),
        );
        let (messages, _) = run_in_child(&path, &missing, false);
        assert_eq!(messages.len(), 2, "{messages:?}");
        for message in messages {
            assert!(!message.contains("Could not read"), "{message}");
            assert!(message.contains("temporary"), "{message}");
            assert!(
                message.contains(&missing.display().to_string()),
                "{message}"
            );
            assert!(message.contains("TMPDIR"), "{message}");
            assert!(
                message.starts_with(&format!(
                    "Failed while writing '{}'",
                    crate::temp_folder_text::reported(&missing)
                )),
                "{message}"
            );
            assert!(
                !message.contains(&format!("utf16.{extension}")),
                "{message}"
            );
        }
    }
}

#[cfg(unix)]
#[test]
fn a_full_temp_disk_reports_once_and_leaves_no_temp_file() {
    if let Some(input) = child_input() {
        return println!("CHILD-ERROR:{}", csv_of(&input).unwrap_err());
    }
    let dir = tempfile::tempdir().unwrap();
    let mut parts = xlsx_parts();
    let rows: String = (0..20_000)
        .map(|row| {
            format!(
                r#"<row r="{n}"><c r="A{n}"><v>{}</v></c></row>"#,
                row * 7919,
                n = row + 2
            )
        })
        .collect();
    let sheet = parts.iter_mut().find(|(name, _)| name == SHEET).unwrap();
    sheet.1 = sheet
        .1
        .replace("</sheetData>", &format!("{rows}</sheetData>"));
    let path = package(dir.path(), "big.xlsx", &parts, |part, text| {
        is_xml(part).then(|| utf16(text, false))
    });
    let temp = dir.path().join("tmp");
    std::fs::create_dir(&temp).unwrap();
    let (messages, stderr) = run_in_child(&path, &temp, true);
    let message = &messages[0];
    assert!(!stderr.contains("ZipWriter::drop"), "{stderr}");
    assert!(!message.contains("Could not read"), "{message}");
    assert!(message.contains("temporary"), "{message}");
    assert!(
        message.starts_with(&format!("Failed while writing '{}'", temp.display())),
        "{message}"
    );
    assert!(!message.contains("big.xlsx"), "{message}");
    assert_eq!(std::fs::read_dir(&temp).unwrap().count(), 0);
}
