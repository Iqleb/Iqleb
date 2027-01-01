use super::support::*;
use crate::common;
use common::write_file;
use iqleb_core::{convert, ConvertOptions, OutputFormat};
#[cfg(unix)]
use std::path::Path;

#[cfg(unix)]
#[test]
fn output_symlink_to_input_is_rejected_without_changing_the_input() {
    let dir = tempfile::tempdir().unwrap();
    let contents = "a,b\n1,2\n";
    let input = write_file(dir.path(), "data.csv", contents);
    let output = dir.path().join("data.parquet");
    std::os::unix::fs::symlink(&input, &output).expect("create output symlink");

    let error = convert(&input, &output, &ConvertOptions::default(), |_| {})
        .expect_err("a symlink to the input must be rejected");
    assert_eq!(error.kind(), "output-is-input", "{error}");
    let message = error.to_string();
    assert!(message.contains(&input.display().to_string()), "{message}");
    assert!(
        message.contains("Pick a different output path."),
        "{message}"
    );
    assert_eq!(std::fs::read_to_string(&input).unwrap(), contents);
}

#[cfg(unix)]
#[test]
fn an_output_that_isnt_a_regular_file_is_refused_before_opening_the_input() {
    use std::os::unix::fs::{symlink, FileTypeExt};

    let dir = tempfile::tempdir().unwrap();
    let target = write_file(dir.path(), "target.jsonl", "the link's target");
    let fifo = dir.path().join("fifo.jsonl");
    let made = std::process::Command::new("mkfifo")
        .arg(&fifo)
        .status()
        .expect("run mkfifo");
    assert!(made.success(), "mkfifo {}", fifo.display());
    let directory = dir.path().join("directory.jsonl");
    std::fs::create_dir(&directory).unwrap();
    let file_link = dir.path().join("file-link.jsonl");
    symlink("target.jsonl", &file_link).unwrap();
    let null_link = dir.path().join("null-link.jsonl");
    symlink("/dev/null", &null_link).unwrap();
    let missing_input = write_file(
        dir.path(),
        "reader-must-not-open-this.xlsx",
        "not a workbook",
    );
    let options = ConvertOptions {
        to: OutputFormat::Jsonl,
        ..Default::default()
    };

    for output in [
        Path::new("/dev/null"),
        fifo.as_path(),
        directory.as_path(),
        file_link.as_path(),
        null_link.as_path(),
    ] {
        let error = convert(&missing_input, output, &options, |_| {})
            .expect_err("a destination that isn't a regular file must be refused");
        assert_write_refused(&error, "output-not-regular-file");
        assert!(
            error
                .to_string()
                .starts_with(&format!("Failed while writing '{}'", output.display())),
            "{error}"
        );
    }
    assert!(std::fs::metadata("/dev/null")
        .unwrap()
        .file_type()
        .is_char_device());
    assert!(std::fs::symlink_metadata(&fifo)
        .unwrap()
        .file_type()
        .is_fifo());
    assert!(std::fs::symlink_metadata(&directory).unwrap().is_dir());
    assert_eq!(
        std::fs::read_link(&file_link).unwrap(),
        Path::new("target.jsonl")
    );
    assert_eq!(
        std::fs::read_to_string(&target).unwrap(),
        "the link's target"
    );
    assert_eq!(
        std::fs::read_link(&null_link).unwrap(),
        Path::new("/dev/null")
    );
    assert_eq!(
        entries(dir.path()),
        [
            "directory.jsonl",
            "fifo.jsonl",
            "file-link.jsonl",
            "null-link.jsonl",
            "reader-must-not-open-this.xlsx",
            "target.jsonl"
        ]
    );
}

#[test]
fn trailing_separator_direct_calls_reject_before_input_reading_or_publication() {
    let dir = tempfile::tempdir().unwrap();
    let missing_input = dir.path().join("missing.csv");
    #[cfg(not(windows))]
    let outputs = [dir.path().join("out/")];
    #[cfg(windows)]
    let outputs = [dir.path().join("out/"), dir.path().join("out\\")];

    for output in outputs {
        for to in [OutputFormat::Jsonl, OutputFormat::Parquet] {
            let options = ConvertOptions {
                to,
                ..Default::default()
            };
            let error = convert(&missing_input, &output, &options, |_| {})
                .expect_err("a directory spelling must fail before reading the input");
            assert_write_refused(&error, "output-not-regular-file");
            assert!(!dir.path().join("out").exists());
        }
    }

    let input = write_file(dir.path(), "data.csv", "a,b\n1,2\n");
    let output = dir.path().join("out/");
    let error = convert(&input, &output, &ConvertOptions::default(), |_| {})
        .expect_err("a directory spelling must be refused before publication");
    assert_write_refused(&error, "output-not-regular-file");
    assert!(!dir.path().join("out").exists());

    let existing = write_file(dir.path(), "kept", "sentinel");
    let output = dir.path().join("kept/");
    let error = convert(&input, &output, &ConvertOptions::default(), |_| {})
        .expect_err("a directory spelling must not replace an existing file");
    assert_write_refused(&error, "output-not-regular-file");
    assert_eq!(std::fs::read(existing).unwrap(), b"sentinel");
}

#[cfg(unix)]
#[test]
fn trailing_backslash_is_a_regular_unix_output_character() {
    assert!(!iqleb_core::output_path_has_trailing_separator(Path::new(
        "out\\"
    )));
}

#[test]
fn unavailable_output_directory_is_reported_before_opening_the_input() {
    let dir = tempfile::tempdir().unwrap();
    let output_dir = dir.path().join("missing-output-directory");
    let missing_input = write_file(
        dir.path(),
        "reader-must-not-open-this.xlsx",
        "not a workbook",
    );

    let error = convert(
        &missing_input,
        &output_dir.join("output.parquet"),
        &ConvertOptions::default(),
        |_| {},
    )
    .expect_err("the unavailable output directory must fail first");
    assert_eq!(error.kind(), "write-failed", "{error}");
    let message = error.to_string();
    assert!(
        message.contains(&output_dir.display().to_string()),
        "error must name the output directory: {message}"
    );
    assert!(
        message.contains("Choose another output directory, create it, or make it writable"),
        "error must tell the user how to recover: {message}"
    );
}

#[test]
fn a_legal_250_byte_output_name_converts_without_leaving_a_staging_file() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "data.csv", "a,b\n1,2\n");
    let name = format!("{}.jsonl", "y".repeat(244));
    let options = ConvertOptions {
        to: OutputFormat::Jsonl,
        ..Default::default()
    };

    let report = convert(&input, &dir.path().join(&name), &options, |_| {})
        .expect("a legal 250-byte output name must convert");
    assert_eq!(report.rows, 1);
    assert_eq!(entries(dir.path()), ["data.csv".to_string(), name]);
}

#[test]
fn an_output_name_the_file_system_refuses_is_named_in_the_error() {
    let dir = tempfile::tempdir().unwrap();
    let missing_input = write_file(
        dir.path(),
        "reader-must-not-open-this.xlsx",
        "not a workbook",
    );
    let options = ConvertOptions {
        to: OutputFormat::Jsonl,
        ..Default::default()
    };
    let mut names = vec![format!("{}.jsonl", "y".repeat(300))];
    if cfg!(windows) {
        names.extend(["a?b.jsonl".to_string(), "a|b.jsonl".to_string()]);
    }

    for name in names {
        let output = dir.path().join(&name);
        let error = convert(&missing_input, &output, &options, |_| {})
            .expect_err("a name the file system refuses can't be written");
        assert_write_refused(&error, "output-name-rejected");
        let message = error.to_string();
        assert!(
            message.starts_with(&format!("Failed while writing '{}'", output.display())),
            "{message}"
        );
        assert!(!message.contains("output directory"), "{message}");
    }
    assert_eq!(entries(dir.path()), ["reader-must-not-open-this.xlsx"]);
}

#[cfg(unix)]
#[test]
fn unwritable_output_directory_is_reported_before_opening_the_input() {
    let dir = tempfile::tempdir().unwrap();
    let output_dir = dir.path().join("read-only-output");
    std::fs::create_dir(&output_dir).expect("create output directory");
    set_mode(&output_dir, 0o555);

    let probe = output_dir.join(".writable-probe");
    let precondition_holds = std::fs::write(&probe, b"probe").is_err();
    let _ = std::fs::remove_file(&probe);

    if !precondition_holds {
        set_mode(&output_dir, 0o755);
        eprintln!(
            "skipping unwritable_output_directory_is_reported_before_opening_the_input: \
             this process can still write through mode 0o555 (likely running as root), \
             so chmod cannot simulate an unwritable directory here"
        );
        return;
    }

    let missing_input = write_file(
        dir.path(),
        "reader-must-not-open-this.xlsx",
        "not a workbook",
    );
    let result = convert(
        &missing_input,
        &output_dir.join("output.parquet"),
        &ConvertOptions::default(),
        |_| {},
    );

    set_mode(&output_dir, 0o755);

    let error = result.expect_err("the unwritable output directory must fail first");
    assert_eq!(error.kind(), "write-failed", "{error}");
    let message = error.to_string();
    assert!(
        message.contains(&output_dir.display().to_string()),
        "error must name the output directory: {message}"
    );
    assert!(
        message.contains("Choose another output directory, create it, or make it writable"),
        "error must tell the user how to recover: {message}"
    );
}

#[cfg(unix)]
fn mode_of(path: &Path) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path).unwrap().permissions().mode() & 0o7777
}

#[cfg(unix)]
fn set_mode(path: &Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
}

#[cfg(unix)]
#[test]
fn replacing_an_existing_output_keeps_its_permission_bits() {
    for mode in [0o600, 0o640, 0o755, 0o444] {
        let dir = tempfile::tempdir().unwrap();
        let input = write_file(dir.path(), "data.tsv", "a\tb\n1\tx\n");
        let output = write_file(dir.path(), "data.csv", "stale");
        set_mode(&output, mode);
        let options = ConvertOptions {
            to: OutputFormat::Csv,
            ..Default::default()
        };

        convert(&input, &output, &options, |_| {}).expect("conversion succeeds");
        assert_eq!(std::fs::read_to_string(&output).unwrap(), "a,b\n1,x\n");
        assert_eq!(mode_of(&output), mode, "mode {mode:o} was not kept");
    }
}

#[cfg(unix)]
#[test]
fn a_new_output_follows_the_umask_not_a_forced_mode() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "data.tsv", "a\tb\n1\tx\n");
    let reference = write_file(dir.path(), "reference", "");
    let output = dir.path().join("data.csv");
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        ..Default::default()
    };

    convert(&input, &output, &options, |_| {}).expect("conversion succeeds");
    assert_eq!(mode_of(&output), mode_of(&reference));
}
