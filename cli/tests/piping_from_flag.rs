use crate::common::{
    run_args, run_between, run_in, run_with_stdin, stderr_of, stdout_of, write_file,
};
use crate::piping_contracts::piped;
use crate::piping_support::CSV;
use iqleb_core::INPUT_EXTENSIONS;

#[test]
fn unknown_from_format_lists_every_registered_input_extension() {
    let out = run_args(&["convert", "-", "--from", "bogus"]);

    assert!(!out.status.success());
    let expected = format!("Use one of: {}, html-tables.", INPUT_EXTENSIONS.join(", "));
    assert!(
        stderr_of(&out).contains(&expected),
        "missing registered extensions: {}",
        stderr_of(&out)
    );
}

#[test]
fn from_help_lists_every_registered_input_extension() {
    let out = run_args(&["convert", "--help"]);

    assert!(out.status.success(), "stderr: {}", stderr_of(&out));
    let normalized = stdout_of(&out)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let expected = format!(
        "Input format for stdin ('-'), which has no extension to sniff, or the token that reads file inputs as that format whatever their extension (needs -o or --output-dir; html-tables reads an HTML page's tables). Supported input extensions: {}.",
        INPUT_EXTENSIONS.join(", ")
    );
    assert!(
        normalized.contains(&expected),
        "missing registered extensions from --from help: {}",
        stdout_of(&out)
    );
}

#[test]
fn psv_stdin_is_accepted_by_from() {
    let out = run_with_stdin(
        &["convert", "-", "--from", "psv", "--to", "jsonl"],
        "id|name\n1|Amina\n2|Omar\n",
    );

    assert!(out.status.success(), "stderr: {}", stderr_of(&out));
    assert_eq!(
        stdout_of(&out),
        "{\"id\":1,\"name\":\"Amina\"}\n{\"id\":2,\"name\":\"Omar\"}\n"
    );
}

#[test]
fn stdin_without_from_is_rejected() {
    let out = run_with_stdin(&["convert", "-", "--to", "jsonl"], CSV);
    assert!(!out.status.success());
    assert!(
        stderr_of(&out).contains("--from"),
        "message: {}",
        stderr_of(&out)
    );
}

#[test]
fn from_without_stdin_is_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let csv = write_file(dir.path(), "people.csv", CSV);

    let out = run_between(&["convert"], &csv, &["--from", "csv", "--to", "jsonl"]);

    assert!(!out.status.success());
    assert!(
        stderr_of(&out).contains("--from only applies"),
        "message: {}",
        stderr_of(&out)
    );
}

#[test]
fn from_with_a_file_is_rejected_in_any_letter_case() {
    let dir = tempfile::tempdir().unwrap();
    let csv = write_file(dir.path(), "people.csv", CSV);
    let target = dir.path().join("people.jsonl");

    for name in ["CSV", "Csv", "TXT", "Parquet"] {
        let args = ["--from", name, "-o", target.to_str().unwrap()];
        let out = run_between(&["convert"], &csv, &args);

        assert_eq!(out.status.code(), Some(1), "{name}");
        assert!(
            stderr_of(&out).contains("--from only applies"),
            "{name}: {}",
            stderr_of(&out)
        );
        assert!(!target.exists(), "{name}");
    }
}

#[test]
fn from_html_tables_reads_a_file_in_any_letter_case() {
    let dir = tempfile::tempdir().unwrap();
    let page = write_file(
        dir.path(),
        "page.html",
        "<table><tr><th>a</th></tr><tr><td>1</td></tr></table>",
    );
    let target = dir.path().join("page.csv");

    for name in ["html-tables", "HTML-Tables"] {
        let args = [
            "--from",
            name,
            "--overwrite",
            "-o",
            target.to_str().unwrap(),
        ];
        let out = run_between(&["convert"], &page, &args);

        assert!(out.status.success(), "{name}: {}", stderr_of(&out));
        let written = std::fs::read_to_string(&target).unwrap();
        assert_eq!(written, "a\n1\n", "{name}");
    }
}

#[test]
fn dash_among_multiple_inputs_is_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let csv = write_file(dir.path(), "people.csv", CSV);

    let out = run_with_stdin(
        &["convert", "-", csv.to_str().unwrap(), "--from", "csv"],
        CSV,
    );
    assert!(!out.status.success());
    assert!(
        stderr_of(&out).contains("must be the only input"),
        "message: {}",
        stderr_of(&out)
    );
}

#[test]
fn jsonl_on_stdin_declared_as_json_is_told_to_pass_from_jsonl() {
    let lines = "{\"a\":1}\n{\"a\":2}\n";
    let refused = run_with_stdin(
        &["convert", "-", "--from", "json", "--to", "csv", "-o", "-"],
        lines,
    );
    assert!(!refused.status.success());
    let message = stderr_of(&refused);
    assert!(
        message.contains("The input looks like JSON Lines (one JSON object per line); pass --from jsonl to read it"),
        "{message}"
    );
    assert!(!message.contains("name it"), "{message}");
    let fixed = run_with_stdin(
        &["convert", "-", "--from", "jsonl", "--to", "csv", "-o", "-"],
        lines,
    );
    assert!(fixed.status.success(), "{}", stderr_of(&fixed));
    assert_eq!(stdout_of(&fixed), "a\n1\n2\n");
}

#[test]
fn an_image_on_stdin_declared_as_another_format_is_told_to_pass_its_own_from() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("pixel.png");
    image::RgbImage::new(4, 4).save(&source).unwrap();
    let png = std::fs::read(&source).unwrap();
    let output = dir.path().join("out.bmp");
    let refused = run_with_stdin(
        &[
            "convert",
            "-",
            "--from",
            "jpg",
            "-o",
            output.to_str().unwrap(),
        ],
        &png,
    );
    assert!(!refused.status.success());
    assert!(
        stderr_of(&refused).contains(
            "standard input isn't valid — expected JPEG: the file holds PNG data; pass --from png"
        ),
        "{}",
        stderr_of(&refused)
    );
    assert!(!stderr_of(&refused).contains("Illegal start bytes"));
}

#[test]
fn stdin_marker_ignores_a_directory_named_dash() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("-")).unwrap();
    write_file(&dir.path().join("-"), "keep.csv", CSV);

    let out = piped(
        dir.path(),
        &["-", "--from", "csv", "--to", "jsonl"],
        CSV.as_bytes(),
    );
    assert!(out.status.success(), "stderr: {}", stderr_of(&out));
    assert_eq!(
        stdout_of(&out),
        "{\"id\":1,\"name\":\"Amina\"}\n{\"id\":2,\"name\":\"Omar\"}\n"
    );

    let out = piped(
        dir.path(),
        &["-", "--from", "csv", "--to", "jsonl", "-o", "out.jsonl"],
        CSV.as_bytes(),
    );
    assert!(out.status.success(), "stderr: {}", stderr_of(&out));
    assert_eq!(
        std::fs::read_to_string(dir.path().join("out.jsonl")).unwrap(),
        "{\"id\":1,\"name\":\"Amina\"}\n{\"id\":2,\"name\":\"Omar\"}\n"
    );

    assert_eq!(
        std::fs::read_to_string(dir.path().join("-").join("keep.csv")).unwrap(),
        CSV
    );
    assert_eq!(std::fs::read_dir(dir.path().join("-")).unwrap().count(), 1);

    let out = run_in(dir.path(), &["convert", "./-"]);
    assert!(!out.status.success());
    assert!(
        stderr_of(&out).contains("is a directory"),
        "{}",
        stderr_of(&out)
    );
}
