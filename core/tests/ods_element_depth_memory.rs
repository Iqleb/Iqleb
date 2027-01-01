#![cfg(target_os = "linux")]

use crate::common::address_space::cap_address_space;
use crate::common::options::options_for;
use std::fs::File;
use std::io::Write;
use std::path::Path;
use std::process::Command;

use iqleb_core::{convert_to_writer, OutputFormat};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

const ADDRESS_SPACE_CAP: u64 = 320 * 1024 * 1024;
const OPEN_DEPTH: usize = 20_000_000;
const CLOSED_DEPTH: usize = 8_000_000;
const CHUNK_ELEMENTS: usize = 100_000;
const CHILD_ENV: &str = "IQLEB_ODS_ELEMENT_DEPTH_CHILD";
const CONTENT_HEAD: &str = "<office:document-content xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:table=\"urn:oasis:names:tc:opendocument:xmlns:table:1.0\" xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\" office:version=\"1.3\"><office:body><office:spreadsheet><table:table table:name=\"Sheet1\"><table:table-row><table:table-cell office:value-type=\"string\"><text:p>x</text:p></table:table-cell></table:table-row></table:table>";
const CONTENT_TAIL: &str = "</office:spreadsheet></office:body></office:document-content>";
const MANIFEST_HEAD: &str = "<manifest:manifest xmlns:manifest=\"urn:oasis:names:tc:opendocument:xmlns:manifest:1.0\" manifest:version=\"1.3\"><manifest:file-entry manifest:full-path=\"/\" manifest:media-type=\"application/vnd.oasis.opendocument.spreadsheet\"/>";
const MANIFEST_TAIL: &str = "</manifest:manifest>";

fn run_child(test: &str) {
    let output = Command::new(std::env::current_exe().expect("test binary path"))
        .arg("--exact")
        .arg(test)
        .arg("--nocapture")
        .env(CHILD_ENV, "1")
        .output()
        .expect("spawn memory-capped child");
    let mut log = String::from_utf8_lossy(&output.stdout).into_owned();
    log.push_str(&String::from_utf8_lossy(&output.stderr));
    assert!(crate::common::passed_one_test(&output), "{log}");
}

fn write_workbook(path: &Path, deep_part: &str, close: bool) {
    let count = if close { CLOSED_DEPTH } else { OPEN_DEPTH };
    let mut zip = ZipWriter::new(File::create(path).expect("create workbook"));
    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    let options = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        .large_file(true);
    zip.start_file("mimetype", stored).expect("start mimetype");
    zip.write_all(b"application/vnd.oasis.opendocument.spreadsheet")
        .expect("write mimetype");
    let opens = "<a>".repeat(CHUNK_ELEMENTS);
    let closes = "</a>".repeat(CHUNK_ELEMENTS);
    for (name, head, tail) in [
        ("META-INF/manifest.xml", MANIFEST_HEAD, MANIFEST_TAIL),
        ("content.xml", CONTENT_HEAD, CONTENT_TAIL),
    ] {
        zip.start_file(name, options).expect("start part");
        zip.write_all(head.as_bytes()).expect("write head");
        if name == deep_part {
            for _ in 0..count / CHUNK_ELEMENTS {
                zip.write_all(opens.as_bytes()).expect("write opens");
            }
            if close {
                for _ in 0..count / CHUNK_ELEMENTS {
                    zip.write_all(closes.as_bytes()).expect("write closes");
                }
            }
        }
        if !(name == deep_part && !close) {
            zip.write_all(tail.as_bytes()).expect("write tail");
        }
    }
    zip.finish().expect("finish workbook");
}

fn refuse_under_cap(deep_part: &str, close: bool, entry: fn(&Path) -> Result<(), String>) {
    let dir = tempfile::tempdir().expect("tempdir");
    let input = dir.path().join("deep.ods");
    write_workbook(&input, deep_part, close);
    cap_address_space(ADDRESS_SPACE_CAP);
    let message = entry(&input).expect_err("a part nested past the depth limit is refused");
    assert!(
        message.contains(&format!(
            "{deep_part}: XML element depth is 33, above the 32 limit"
        )),
        "{message}"
    );
}

fn convert_entry(input: &Path) -> Result<(), String> {
    let options = options_for(OutputFormat::Csv);
    convert_to_writer(input, &options, &mut Vec::new(), |_| {})
        .map(drop)
        .map_err(|error| error.to_string())
}

fn sheets_entry(input: &Path) -> Result<(), String> {
    iqleb_core::sheets(input)
        .map(drop)
        .map_err(|error| error.to_string())
}

fn sheet_names_entry(input: &Path) -> Result<(), String> {
    iqleb_core::sheet_names(input)
        .map(drop)
        .map_err(|error| error.to_string())
}

macro_rules! capped_refusal {
    ($name:ident, $part:expr, $close:expr, $entry:expr) => {
        #[test]
        fn $name() {
            if std::env::var(CHILD_ENV).is_ok() {
                refuse_under_cap($part, $close, $entry);
                return;
            }
            run_child(concat!("ods_element_depth_memory::", stringify!($name)));
        }
    };
}

capped_refusal!(
    an_unclosed_deep_content_part_is_refused_under_an_address_space_cap,
    "content.xml",
    false,
    convert_entry
);
capped_refusal!(
    a_closed_deep_content_part_is_refused_under_an_address_space_cap,
    "content.xml",
    true,
    convert_entry
);
capped_refusal!(
    sheets_refuses_a_deep_content_part_under_an_address_space_cap,
    "content.xml",
    false,
    sheets_entry
);
capped_refusal!(
    sheet_names_refuses_a_deep_content_part_under_an_address_space_cap,
    "content.xml",
    false,
    sheet_names_entry
);
