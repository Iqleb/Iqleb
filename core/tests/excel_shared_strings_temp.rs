use crate::common::write_file;
use iqleb_core::{convert, inspect, ConvertOptions, OutputFormat};
use std::io::Write;
use std::path::{Path, PathBuf};

const HEADER: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#;
const MAIN: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const CHILD: &str = "IQLEB_SHARED_STRINGS_TEMP_CHILD";

const ROWS: usize = 400;

fn workbook(dir: &Path) -> PathBuf {
    let strings: String = (0..ROWS)
        .map(|n| {
            format!(
                "<si><t>row-{n}-{:016x}</t></si>",
                (n as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
            )
        })
        .collect();
    let rows: String = (0..ROWS)
        .map(|n| {
            format!(
                r#"<row r="{r}"><c r="A{r}" t="s"><v>{n}</v></c></row>"#,
                r = n + 1
            )
        })
        .collect();
    let relationships = |body: &str| {
        format!(
            r#"{HEADER}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{body}</Relationships>"#
        )
    };
    let parts = [
        (
            "[Content_Types].xml",
            format!(
                r#"{HEADER}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="xml" ContentType="application/xml"/></Types>"#
            ),
        ),
        (
            "_rels/.rels",
            relationships(&format!(
                r#"<Relationship Id="rId1" Type="{REL}/officeDocument" Target="xl/workbook.xml"/>"#
            )),
        ),
        (
            "xl/workbook.xml",
            format!(
                r#"{HEADER}<workbook xmlns="{MAIN}" xmlns:r="{REL}"><sheets><sheet name="S1" sheetId="1" r:id="rId1"/></sheets></workbook>"#
            ),
        ),
        (
            "xl/_rels/workbook.xml.rels",
            relationships(&format!(
                r#"<Relationship Id="rId1" Type="{REL}/worksheet" Target="worksheets/sheet1.xml"/><Relationship Id="rId2" Type="{REL}/sharedStrings" Target="sharedStrings.xml"/>"#
            )),
        ),
        (
            "xl/sharedStrings.xml",
            format!(
                r#"{HEADER}<sst xmlns="{MAIN}" count="{ROWS}" uniqueCount="{ROWS}">{strings}</sst>"#
            ),
        ),
        (
            "xl/worksheets/sheet1.xml",
            format!(
                r#"{HEADER}<worksheet xmlns="{MAIN}"><sheetData>{rows}</sheetData></worksheet>"#
            ),
        ),
    ];
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, text) in parts {
        zip.start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(text.as_bytes()).unwrap();
    }
    write_file(dir, "names.xlsx", zip.finish().unwrap().into_inner())
}

fn failures_in_child(input: &Path, temp: &Path) -> Vec<String> {
    let test = std::thread::current().name().unwrap().to_string();
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", &test, "--include-ignored", "--nocapture"])
        .env(CHILD, input)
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
    messages
}

#[test]
fn an_unusable_temp_folder_is_reported_as_a_temp_failure_naming_the_folder() {
    if let Some(input) = std::env::var_os(CHILD).map(PathBuf::from) {
        let options = ConvertOptions {
            to: OutputFormat::Csv,
            ..Default::default()
        };
        let output = input.with_extension("out.csv");
        let report = || {
            println!(
                "CHILD-ERROR:{}",
                convert(&input, &output, &options, |_| {}).unwrap_err()
            );
            println!("CHILD-ERROR:{}", inspect(&input, None).unwrap_err());
        };
        report();
        let mut shared = iqleb_core::share_archives(&[]);
        shared.share_workbooks(std::slice::from_ref(&input));
        return report();
    }
    let dir = tempfile::tempdir().unwrap();
    let input = workbook(dir.path());
    let file = write_file(dir.path(), "temp-is-a-file", b"x");
    for temp in [dir.path().join("no-such-temp-folder"), file] {
        let messages = failures_in_child(&input, &temp);
        assert_eq!(messages.len(), 4, "{messages:?}");
        for message in messages {
            assert!(
                message.starts_with(&format!(
                    "Failed while writing '{}'",
                    crate::temp_folder_text::reported(&temp)
                )),
                "{message}"
            );
            assert!(!message.contains("names.xlsx"), "{message}");
            assert!(message.contains("temporary"), "{message}");
            assert!(message.contains(&temp.display().to_string()), "{message}");
            assert!(message.contains("TMPDIR"), "{message}");
            assert!(!message.contains("Failed while reading"), "{message}");
        }
    }
}

fn corrupted(dir: &Path, name: &str, corrupt: impl Fn(&mut [u8], usize, usize, u32)) -> PathBuf {
    let mut bytes = std::fs::read(workbook(dir)).unwrap();
    let (start, size, crc) = {
        let mut archive = zip::ZipArchive::new(std::io::Cursor::new(&bytes)).unwrap();
        let entry = archive.by_name("xl/sharedStrings.xml").unwrap();
        (
            entry.data_start().unwrap() as usize,
            entry.compressed_size() as usize,
            entry.crc32(),
        )
    };
    corrupt(&mut bytes, start, size, crc);
    write_file(dir, name, bytes)
}

fn flip_a_byte(bytes: &mut [u8], start: usize, size: usize, _: u32) {
    bytes[start + size / 2] ^= 0xFF;
}

fn break_the_first_byte(bytes: &mut [u8], start: usize, _: usize, _: u32) {
    bytes[start] = 0xFF;
}

fn zero_the_tail(bytes: &mut [u8], start: usize, size: usize, _: u32) {
    bytes[start + size - 8..start + size].fill(0);
}

fn patch_the_checksum(bytes: &mut [u8], _: usize, _: usize, crc: u32) {
    let (old, new) = (crc.to_le_bytes(), (crc ^ 1).to_le_bytes());
    for at in 0..bytes.len() - 4 {
        if bytes[at..at + 4] == old {
            bytes[at..at + 4].copy_from_slice(&new);
        }
    }
}

#[test]
fn a_corrupt_text_table_is_still_a_read_failure_not_a_temp_failure() {
    let dir = tempfile::tempdir().unwrap();
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        ..Default::default()
    };
    type Corruption = fn(&mut [u8], usize, usize, u32);
    let cases: [(&str, Corruption); 4] = [
        ("leading", break_the_first_byte),
        ("flipped", flip_a_byte),
        ("truncated", zero_the_tail),
        ("checksum", patch_the_checksum),
    ];
    for (label, corrupt) in cases {
        let path = corrupted(dir.path(), &format!("{label}.xlsx"), corrupt);
        let report = || {
            [
                convert(&path, &dir.path().join("out.csv"), &options, |_| {})
                    .unwrap_err()
                    .to_string(),
                inspect(&path, None).unwrap_err().to_string(),
            ]
        };
        let alone = report();
        let mut shared = iqleb_core::share_archives(&[]);
        shared.share_workbooks(std::slice::from_ref(&path));
        for message in alone.into_iter().chain(report()) {
            assert!(
                message.starts_with("Failed while reading")
                    || message.ends_with("it is probably damaged"),
                "{label}: {message}"
            );
            assert!(
                message.contains(&format!("{label}.xlsx")),
                "{label}: {message}"
            );
            assert!(!message.contains("temporary"), "{label}: {message}");
            assert!(!message.contains("TMPDIR"), "{label}: {message}");
        }
    }
}
