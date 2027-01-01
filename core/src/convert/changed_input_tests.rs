use super::*;
use crate::read::text_parallel::{AFTER_FIRST_PASS, AFTER_STAMP};
use crate::read::{self, SchemaScope};
use rust_xlsxwriter::Workbook;
use std::time::{Duration, SystemTime};

const ROWS: usize = 3000;

#[derive(Clone, Copy, Debug)]
enum Change {
    Replace,
    ReplaceIdentical,
    Truncate,
    Append,
    Touch,
}

const CHANGES: [Change; 5] = [
    Change::Replace,
    Change::ReplaceIdentical,
    Change::Truncate,
    Change::Append,
    Change::Touch,
];

type Hook = std::cell::RefCell<Option<Box<dyn FnOnce()>>>;

fn json_bytes(with_f: bool, prefix: &str) -> Vec<u8> {
    let records: Vec<String> = (0..ROWS)
        .map(|i| {
            if with_f {
                format!("{{\"id\":{i},\"v\":\"{prefix}{i}\",\"f\":{}.5}}", i)
            } else {
                format!("{{\"id\":{i},\"v\":\"{prefix}{i}\"}}")
            }
        })
        .collect();
    format!("[{}]", records.join(",")).into_bytes()
}

fn xlsx_bytes(with_f: bool) -> Vec<u8> {
    let mut workbook = Workbook::new();
    let sheet = workbook.add_worksheet();
    sheet.write_string(0, 0, "id").unwrap();
    sheet.write_string(0, 1, "v").unwrap();
    if with_f {
        sheet.write_string(0, 2, "f").unwrap();
    }
    for i in 0..ROWS {
        let row = i as u32 + 1;
        sheet.write_number(row, 0, i as f64).unwrap();
        sheet.write_string(row, 1, format!("value-{i}")).unwrap();
        if with_f {
            sheet.write_number(row, 2, i as f64 + 0.5).unwrap();
        }
    }
    workbook.save_to_buffer().unwrap()
}

fn apply(path: &Path, change: Change, replacement: &[u8]) {
    let modified = std::fs::metadata(path).unwrap().modified().unwrap();
    let open = || std::fs::OpenOptions::new().write(true).open(path).unwrap();
    match change {
        Change::Replace | Change::ReplaceIdentical => {
            let sibling = path.with_extension("replacement");
            let identical = matches!(change, Change::ReplaceIdentical);
            let bytes = if identical {
                std::fs::read(path).unwrap()
            } else {
                replacement.to_vec()
            };
            std::fs::write(&sibling, bytes).unwrap();
            if identical {
                std::fs::File::options()
                    .write(true)
                    .open(&sibling)
                    .unwrap()
                    .set_modified(modified)
                    .unwrap();
            }
            std::fs::rename(&sibling, path).unwrap();
        }
        Change::Truncate => {
            let file = open();
            file.set_len(file.metadata().unwrap().len() / 2).unwrap();
            file.set_modified(modified).unwrap();
        }
        Change::Append => {
            let mut file = std::fs::OpenOptions::new().append(true).open(path).unwrap();
            file.write_all(b"\n ").unwrap();
            file.set_modified(modified).unwrap();
        }
        Change::Touch => open()
            .set_modified(SystemTime::now() + Duration::from_secs(3600))
            .unwrap(),
    }
}

fn arm(
    hook: &'static std::thread::LocalKey<Hook>,
    path: &Path,
    change: Change,
    replacement: &[u8],
) {
    let (path, replacement) = (path.to_path_buf(), replacement.to_vec());
    hook.with(|slot| {
        *slot.borrow_mut() = Some(Box::new(move || apply(&path, change, &replacement)));
    });
}

fn disarm() {
    AFTER_STAMP.with(|slot| slot.borrow_mut().take());
    AFTER_FIRST_PASS.with(|slot| slot.borrow_mut().take());
}

fn to_csv(input: &Path, output: &Path) -> Result<ConvertReport, IqlebError> {
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        ..Default::default()
    };
    let resources = ResourceArbiter::new(4, 2048 << 20);
    convert_with_resources(input, output, &options, &resources, |_| {})
}

fn assert_refused_with(
    name: &str,
    old: &[u8],
    replacement: &[u8],
    hook: &'static std::thread::LocalKey<Hook>,
    change: Change,
) {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join(name);
    let output = dir.path().join("out.csv");
    std::fs::write(&input, old).unwrap();
    arm(hook, &input, change, replacement);
    let result = to_csv(&input, &output);
    disarm();
    let context = format!("{name} {change:?}");
    let message = result
        .expect_err(&format!("{context}: a changed input must be refused"))
        .to_string();
    assert!(message.contains(name), "{context}: {message}");
    assert!(
        message.contains("changed while it was being read"),
        "{context}: {message}"
    );
    assert!(!output.exists(), "{context}");
    let left: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| *path != input)
        .collect();
    assert!(left.is_empty(), "{context}: {left:?}");
}

fn assert_converts(name: &str, bytes: &[u8], columns: &str) {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join(name);
    let output = dir.path().join("out.csv");
    std::fs::write(&input, bytes).unwrap();
    let report = to_csv(&input, &output).unwrap();
    assert_eq!(report.rows, ROWS as u64);
    let text = std::fs::read_to_string(&output).unwrap();
    assert_eq!(text.lines().next().unwrap(), columns);
    assert_eq!(text.lines().count(), ROWS + 1);
}

#[test]
fn an_unchanged_json_and_workbook_still_convert_completely() {
    assert_converts("data.json", &json_bytes(true, "value-"), "id,v,f");
    assert_converts("data.xlsx", &xlsx_bytes(true), "id,v,f");
    assert_converts("data.xlsm", &xlsx_bytes(true), "id,v,f");
}

#[test]
fn a_json_changed_after_the_first_open_is_refused() {
    let (old, new) = (json_bytes(true, "value-"), json_bytes(false, "a"));
    for change in CHANGES {
        assert_refused_with("data.json", &old, &new, &AFTER_STAMP, change);
    }
}

#[test]
fn a_json_changed_after_the_discovery_pass_is_refused() {
    let (old, new) = (json_bytes(true, "value-"), json_bytes(false, "a"));
    for change in CHANGES {
        assert_refused_with("data.json", &old, &new, &AFTER_FIRST_PASS, change);
    }
}

#[test]
fn a_json_replaced_by_a_broken_file_after_its_top_level_is_classified_reports_the_change() {
    assert_refused_with(
        "data.json",
        &json_bytes(true, "value-"),
        b"[{\"id\":1},{\"id\":",
        &AFTER_STAMP,
        Change::Replace,
    );
}

#[test]
fn a_workbook_changed_after_the_first_open_is_refused() {
    let (old, new) = (xlsx_bytes(true), xlsx_bytes(false));
    for name in ["data.xlsx", "data.xlsm"] {
        for change in CHANGES {
            assert_refused_with(name, &old, &new, &AFTER_STAMP, change);
        }
    }
}

#[test]
fn a_workbook_changed_between_the_passes_is_refused() {
    let (old, new) = (xlsx_bytes(true), xlsx_bytes(false));
    for name in ["data.xlsx", "data.xlsm"] {
        for change in CHANGES {
            assert_refused_with(name, &old, &new, &AFTER_FIRST_PASS, change);
        }
    }
}

#[test]
fn the_other_workbook_readers_refuse_a_changed_file() {
    let fixtures: [(&str, &[u8]); 3] = [
        (
            "data.xlsb",
            include_bytes!("../../tests/fixtures/error-cells/errors.xlsb"),
        ),
        (
            "data.xls",
            include_bytes!("../../tests/fixtures/xls/plain.xls"),
        ),
        (
            "data.ods",
            include_bytes!("../../tests/fixtures/people.ods"),
        ),
    ];
    for (name, bytes) in fixtures {
        for change in CHANGES {
            assert_refused_with(name, bytes, bytes, &AFTER_STAMP, change);
        }
    }
}

fn open_reader(path: &Path, format: InputFormat) -> Result<read::BatchSource, IqlebError> {
    read::open(
        path,
        format,
        None,
        &CsvOptions::default(),
        &[],
        SchemaScope::Complete(&mut |_| {}),
        &crate::cancel::ConversionCancellation::new(),
    )
}

fn fixture(name: &str, bytes: &[u8]) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(name);
    std::fs::write(&path, bytes).unwrap();
    (dir, path)
}

fn message_of(result: Result<(), IqlebError>) -> String {
    result
        .expect_err("a changed input must be refused")
        .to_string()
}

fn drain(mut source: read::BatchSource) -> Result<(), IqlebError> {
    source.batches.try_for_each(|batch| batch.map(|_| ()))
}

#[test]
fn a_file_changed_between_the_passes_is_refused_when_it_is_opened() {
    for (name, bytes, format) in [
        ("data.json", json_bytes(true, "value-"), InputFormat::Json),
        ("data.xlsx", xlsx_bytes(true), InputFormat::Xlsx),
    ] {
        let (_dir, path) = fixture(name, &bytes);
        arm(&AFTER_FIRST_PASS, &path, Change::Touch, &[]);
        let result = open_reader(&path, format);
        disarm();
        let message = result.err().expect("open must refuse").to_string();
        assert!(
            message.contains("changed while it was being read"),
            "{name}: {message}"
        );
    }
}

#[test]
fn a_file_changed_after_it_was_opened_is_refused_before_the_stream_ends() {
    for (name, bytes, format) in [
        ("data.json", json_bytes(true, "value-"), InputFormat::Json),
        ("data.xlsx", xlsx_bytes(true), InputFormat::Xlsx),
        ("data.xlsm", xlsx_bytes(true), InputFormat::Xlsx),
    ] {
        for change in CHANGES {
            let (_dir, path) = fixture(name, &bytes);
            let source = open_reader(&path, format).unwrap();
            apply(&path, change, &bytes);
            let message = message_of(drain(source));
            assert!(
                message.contains("changed while it was being read"),
                "{name} {change:?}: {message}"
            );
        }
    }
}

#[test]
fn an_unchanged_file_streams_to_the_end_without_error() {
    for (name, bytes, format) in [
        ("data.json", json_bytes(true, "value-"), InputFormat::Json),
        ("data.xlsx", xlsx_bytes(true), InputFormat::Xlsx),
    ] {
        let (_dir, path) = fixture(name, &bytes);
        drain(open_reader(&path, format).unwrap()).unwrap();
    }
}
