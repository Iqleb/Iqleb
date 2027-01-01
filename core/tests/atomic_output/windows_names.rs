use super::support::*;
use crate::common;
use common::write_file;
use iqleb_core::{
    convert, convert_on_existing, ConversionCancellation, ConvertOptions, OnExisting, OutputFormat,
};
use std::path::Path;
#[cfg(windows)]
use std::path::PathBuf;

#[cfg(windows)]
#[test]
fn windows_reserved_device_names_are_refused_before_opening_the_input() {
    const NAMES: [&str; 33] = [
        "NUL", "CON", "PRN", "AUX", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
        "COM9", "COM¹", "COM²", "COM³", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7",
        "LPT8", "LPT9", "LPT¹", "LPT²", "LPT³", "prn", "aUx", "CONIN$", "CONOUT$", "conout$",
    ];
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "reader-must-not-open-this.xlsx",
        "not a workbook",
    );
    let options = ConvertOptions {
        to: OutputFormat::Jsonl,
        ..Default::default()
    };

    for name in NAMES {
        for suffix in ["", ".jsonl", ".tar.gz"] {
            let output = dir.path().join(format!("{name}{suffix}"));
            let error = convert(&input, &output, &options, |_| {})
                .expect_err("a reserved Windows device name must be refused before opening input");
            assert_write_refused(&error, "output-not-regular-file");
            assert!(error.to_string().contains(&output.display().to_string()));
        }
    }
    assert_eq!(entries(dir.path()), ["reader-must-not-open-this.xlsx"]);
}

#[cfg(windows)]
#[test]
fn windows_non_device_names_with_reserved_prefixes_remain_regular_outputs() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "data.csv", "a,b\n1,2\n");
    let options = ConvertOptions {
        to: OutputFormat::Jsonl,
        ..Default::default()
    };

    for name in [
        "COM0",
        "COM10",
        "COM1x",
        "LPT0",
        "LPT10",
        "AUXILIARY",
        "report.AUX.jsonl",
    ] {
        let output = dir.path().join(name);
        convert(&input, &output, &options, |_| {}).expect("an ordinary name must convert");
        assert!(std::fs::metadata(output).unwrap().is_file(), "{name}");
    }
}

#[cfg(windows)]
#[test]
fn windows_colon_in_output_name_is_rejected_without_residue() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "reader-must-not-open-this.xlsx",
        "not a workbook",
    );
    let sentinel = write_file(dir.path(), "export 10", "keep this file");
    let options = ConvertOptions {
        to: OutputFormat::Jsonl,
        ..Default::default()
    };

    for name in ["export 10:30.jsonl", "report 10:30:15.jsonl"] {
        let output = dir.path().join(name);
        let error = convert(&input, &output, &options, |_| {})
            .expect_err("a colon in a Windows file name must be rejected first");
        assert_write_refused(&error, "output-name-rejected");
        assert!(error.to_string().contains(&output.display().to_string()));
        assert!(!error.to_string().contains("output directory"));
    }

    assert_eq!(std::fs::read_to_string(sentinel).unwrap(), "keep this file");
    assert_eq!(
        entries(dir.path()),
        ["export 10", "reader-must-not-open-this.xlsx"]
    );
}

#[cfg(windows)]
#[test]
fn windows_drive_prefix_colon_is_not_in_the_output_file_name() {
    assert!(iqleb_core::validate_output_path(Path::new(r"C:out.jsonl")).is_ok());
}

#[cfg(windows)]
#[test]
fn windows_verbatim_paths_can_name_regular_device_files() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "data.csv", "a,b\n1,2\n");
    let options = ConvertOptions {
        to: OutputFormat::Jsonl,
        ..Default::default()
    };

    for name in ["NUL", "PRN"] {
        let ordinary = dir.path().join(name);
        let output = PathBuf::from(format!(r"\\?\{}", ordinary.display()));
        convert(&input, &output, &options, |_| {})
            .expect("verbatim paths can name regular device files");
        assert!(std::fs::metadata(&output).unwrap().is_file());
        assert_eq!(
            std::fs::read_to_string(&output).unwrap(),
            "{\"a\":1,\"b\":2}\n"
        );
    }
    assert_eq!(
        entries(dir.path()),
        ["NUL".to_string(), "PRN".to_string(), "data.csv".to_string()]
    );
}

#[cfg(windows)]
#[test]
fn differently_cased_output_spelling_is_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "data.csv", "a,b\n1,2\n");
    let output = dir.path().join("DATA.CSV");

    let error = convert(&input, &output, &ConvertOptions::default(), |_| {})
        .expect_err("a case-only spelling difference must still be the input");
    assert_eq!(error.kind(), "output-is-input", "{error}");
    assert!(
        error.to_string().contains("Pick a different output path."),
        "{error}"
    );
}

#[cfg(windows)]
fn short_name(path: &Path) -> Option<PathBuf> {
    use std::process::Command;

    let command = format!(r#"for %I in ("{}") do @echo %~sI"#, path.display());
    let output = Command::new("cmd")
        .args(["/d", "/s", "/c", &command])
        .output()
        .ok()?;
    let short = PathBuf::from(String::from_utf8_lossy(&output.stdout).trim());
    (output.status.success() && short != path && short.exists()).then_some(short)
}

#[cfg(windows)]
#[test]
fn eight_dot_three_output_spelling_is_rejected_when_available() {
    let dir = tempfile::tempdir().unwrap();
    let long_dir = dir.path().join("directory with a deliberately long name");
    std::fs::create_dir(&long_dir).expect("create long-name directory");
    let input = write_file(
        &long_dir,
        "input with a deliberately long name.csv",
        "a,b\n1,2\n",
    );
    let Some(output) = short_name(&input) else {
        return;
    };

    let error = convert(&input, &output, &ConvertOptions::default(), |_| {})
        .expect_err("an 8.3 output spelling must still be the input");
    assert_eq!(error.kind(), "output-is-input", "{error}");
    assert!(
        error.to_string().contains("Pick a different output path."),
        "{error}"
    );
}

#[cfg(windows)]
fn convert_while_reader_holds_staging(
    dir: &Path,
    input: &Path,
    output: &Path,
    cancel: bool,
    on_existing: OnExisting,
) -> (iqleb_core::IqlebError, Vec<String>) {
    use std::os::windows::fs::OpenOptionsExt;
    const SHARE_READ_AND_WRITE: u32 = 0x1 | 0x2;
    let options = ConvertOptions {
        to: OutputFormat::Jsonl,
        ..Default::default()
    };
    let token = ConversionCancellation::new();
    let mut reader = None;
    let error = convert_on_existing(input, output, &options, on_existing, &token, |_| {
        if reader.is_none() {
            let staged = std::fs::read_dir(dir)
                .unwrap()
                .map(|entry| entry.unwrap().path())
                .find(|path| path.extension().is_some_and(|ext| ext == "iqleb-tmp"));
            if let Some(staged) = staged {
                reader = Some(
                    std::fs::OpenOptions::new()
                        .read(true)
                        .share_mode(SHARE_READ_AND_WRITE)
                        .open(staged)
                        .unwrap(),
                );
                if cancel {
                    token.cancel();
                } else {
                    std::fs::write(output, LATE_WRITER).unwrap();
                }
            }
        }
    })
    .expect_err("the conversion must fail");
    assert!(reader.is_some(), "the reader never opened the staging file");
    let held = entries(dir);
    drop(reader);
    (error, held)
}

#[cfg(windows)]
fn wait_until_only(dir: &Path, expected: &[&str]) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while entries(dir) != expected {
        assert!(
            std::time::Instant::now() < deadline,
            "staging file was never reclaimed: {:?}",
            entries(dir)
        );
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

#[cfg(windows)]
#[test]
fn a_blocked_staging_cleanup_completes_once_the_reader_closes_after_cancellation() {
    for existing in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let input = write_file(dir.path(), "data.csv", "n\n17\n");
        let output = dir.path().join("data.jsonl");
        let mut expected = vec!["data.csv"];
        if existing {
            std::fs::write(&output, "SENTINEL").unwrap();
            expected.insert(1, "data.jsonl");
        }
        let (error, held) = convert_while_reader_holds_staging(
            dir.path(),
            &input,
            &output,
            true,
            OnExisting::Replace,
        );
        assert_eq!(error.kind(), "cancelled");
        assert!(held.iter().any(|name| name.ends_with(".iqleb-tmp")));
        if existing {
            assert_eq!(std::fs::read_to_string(&output).unwrap(), "SENTINEL");
        }
        wait_until_only(dir.path(), &expected);
    }
}

#[cfg(windows)]
#[test]
fn a_blocked_staging_cleanup_completes_once_the_reader_closes_after_failure() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "data.csv", "n\n17\n");
    let output = dir.path().join("data.jsonl");
    let (error, _) = convert_while_reader_holds_staging(
        dir.path(),
        &input,
        &output,
        false,
        OnExisting::Preserve,
    );
    assert!(error.is_destination_occupied(), "{error}");
    assert_eq!(std::fs::read_to_string(&output).unwrap(), LATE_WRITER);
    wait_until_only(dir.path(), &["data.csv", "data.jsonl"]);
}

#[cfg(windows)]
#[test]
fn output_path_exists_sees_a_dangling_junction() {
    let dir = tempfile::tempdir().unwrap();
    let junction = dir.path().join("link");
    common::make_junction(&junction, &dir.path().join("missing"));

    assert!(iqleb_core::output_path_exists(&junction));
    assert!(!iqleb_core::output_path_exists(&dir.path().join("absent")));
}
