use crate::common::{formats_json, run_in as run, stderr_of, stdout_of, write_file};
use rust_xlsxwriter::Workbook;
use std::path::Path;

const EXTENSIONS: [&str; 3] = ["xltx", "xltm", "xlam"];
const REFUSAL: &str = "isn't valid — expected an Excel or ODS workbook";

fn workbook_bytes() -> Vec<u8> {
    let mut workbook = Workbook::new();
    let first = workbook.add_worksheet().set_name("people").unwrap();
    first.write_string(0, 0, "id").unwrap();
    first.write_string(0, 1, "name").unwrap();
    first.write_number(1, 0, 1.0).unwrap();
    first.write_string(1, 1, "ada").unwrap();
    first.write_number(2, 0, 2.0).unwrap();
    first.write_string(2, 1, "bob").unwrap();
    let second = workbook.add_worksheet().set_name("pets").unwrap();
    second.write_string(0, 0, "kind").unwrap();
    second.write_string(1, 0, "cat").unwrap();
    workbook.save_to_buffer().unwrap()
}

fn csv_of(dir: &Path, name: &str, extra: &[&str]) -> String {
    let mut args = vec!["convert", name, "--to", "csv", "-o", "-"];
    args.extend_from_slice(extra);
    let output = run(dir, &args);
    assert!(output.status.success(), "{name}: {}", stderr_of(&output));
    stdout_of(&output)
}

#[test]
fn template_and_add_in_names_convert_like_the_same_package_named_xlsx() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "book.xlsx", workbook_bytes());
    let expected = csv_of(dir.path(), "book.xlsx", &[]);
    assert_eq!(expected, "id,name\n1,ada\n2,bob\n");
    for extension in EXTENSIONS {
        for name in [
            format!("book.{extension}"),
            format!("BOOK.{}", extension.to_uppercase()),
        ] {
            write_file(dir.path(), &name, workbook_bytes());
            assert_eq!(csv_of(dir.path(), &name, &[]), expected, "{name}");
            assert_eq!(
                csv_of(dir.path(), &name, &["--sheet", "pets"]),
                "kind\ncat\n"
            );
        }
    }
}

#[test]
fn template_and_add_in_names_inspect_and_plan_like_xlsx() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "book.xlsx", workbook_bytes());
    let listed = stdout_of(&run(dir.path(), &["inspect", "book.xlsx", "--list-sheets"]));
    assert!(listed.contains("people"));
    for extension in EXTENSIONS {
        let name = format!("book.{extension}");
        write_file(dir.path(), &name, workbook_bytes());
        let output = run(dir.path(), &["inspect", &name]);
        assert!(output.status.success(), "{name}: {}", stderr_of(&output));
        assert!(stdout_of(&output).contains("format:  Excel (xlsx)"));
        assert_eq!(
            stdout_of(&run(dir.path(), &["inspect", &name, "--list-sheets"])),
            listed.replace("book.xlsx", &name)
        );
        let plan = run(dir.path(), &["convert", &name, "--to", "csv", "--dry-run"]);
        assert!(plan.status.success(), "{name}: {}", stderr_of(&plan));
        assert!(
            stdout_of(&plan).contains("book.csv"),
            "{name}: {}",
            stdout_of(&plan)
        );
    }
}

#[test]
fn template_and_add_in_names_write_output_named_from_the_stem() {
    let dir = tempfile::tempdir().unwrap();
    for extension in EXTENSIONS {
        let name = format!("book.{extension}");
        write_file(dir.path(), &name, workbook_bytes());
        let output = run(dir.path(), &["convert", &name, "--to", "csv"]);
        assert!(output.status.success(), "{name}: {}", stderr_of(&output));
        assert_eq!(
            std::fs::read_to_string(dir.path().join("book.csv")).unwrap(),
            "id,name\n1,ada\n2,bob\n"
        );
        std::fs::remove_file(dir.path().join("book.csv")).unwrap();
    }
}

#[test]
fn template_and_add_in_names_that_are_not_workbooks_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    for extension in EXTENSIONS {
        for (name, body) in [
            (
                format!("text.{extension}"),
                "a,b\n1,2\n".as_bytes().to_vec(),
            ),
            (
                format!("page.{extension}"),
                b"<html><body>hi</body></html>".to_vec(),
            ),
        ] {
            write_file(dir.path(), &name, body);
            let output = run(dir.path(), &["convert", &name, "--to", "csv", "-o", "-"]);
            assert!(!output.status.success(), "{name}");
            assert!(
                stderr_of(&output).contains(REFUSAL),
                "{name}: {}",
                stderr_of(&output)
            );
        }
    }
}

#[test]
fn other_spreadsheet_template_names_stay_unrecognized() {
    let dir = tempfile::tempdir().unwrap();
    for name in [
        "book.xlt",
        "book.xla",
        "book.xltb",
        "book.xlsx.bak",
        "book.xltx.bak",
    ] {
        write_file(dir.path(), name, workbook_bytes());
        let output = run(dir.path(), &["convert", name, "--to", "csv", "-o", "-"]);
        assert!(!output.status.success(), "{name}");
        assert!(
            stderr_of(&output).contains("has an unrecognized extension"),
            "{name}"
        );
    }
}

#[test]
fn compressed_template_wrapper_is_refused_like_compressed_xlsx() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["book.xlsx.gz", "book.xltx.gz"] {
        write_file(dir.path(), name, workbook_bytes());
        let output = run(dir.path(), &["convert", name, "--to", "csv", "-o", "-"]);
        assert!(!output.status.success(), "{name}");
        assert!(
            stderr_of(&output).contains("has a compression suffix"),
            "{name}"
        );
    }
}

#[test]
fn formats_json_lists_template_and_add_in_extensions_under_xlsx() {
    let value = formats_json();
    let entry = value["formats"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["canonicalFormat"] == "xlsx")
        .unwrap();
    let accepted: Vec<&str> = entry["acceptedExtensions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|extension| extension.as_str().unwrap())
        .collect();
    for extension in EXTENSIONS {
        assert!(accepted.contains(&extension), "{extension}: {accepted:?}");
    }
}

#[test]
fn template_destination_never_receives_an_xlsx_package() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "data.csv", "a\n1\n");
    for extension in EXTENSIONS {
        let target = format!("out.{extension}");
        run(dir.path(), &["convert", "data.csv", "-o", &target]);
        let written = std::fs::read(dir.path().join(&target)).unwrap_or_default();
        assert!(!written.starts_with(b"PK"), "{target}");
    }
}

#[test]
fn refusal_sentences_name_template_and_add_in_extensions() {
    let dir = tempfile::tempdir().unwrap();
    let names = ".xlsm, .xltx, .xltm, .xlam, .xls,";
    write_file(dir.path(), "book.foo", "x");
    let unrecognized = run(
        dir.path(),
        &["convert", "book.foo", "--to", "csv", "-o", "-"],
    );
    assert!(stderr_of(&unrecognized).contains(names));
    write_file(dir.path(), "data.csv", "a\n1\n");
    let selector = run(
        dir.path(),
        &[
            "convert", "data.csv", "--sheet", "1", "--to", "json", "-o", "-",
        ],
    );
    assert!(stderr_of(&selector).contains(names));
    let listing = run(dir.path(), &["inspect", "data.csv", "--list-sheets"]);
    assert!(stderr_of(&listing).contains("(.xlsx, .xlsm, .xltx, .xltm, .xlam, .xls,"));
    let bytes = workbook_bytes();
    for extension in EXTENSIONS {
        let name = format!("cut.{extension}");
        write_file(dir.path(), &name, &bytes[..100]);
        let damaged = run(dir.path(), &["convert", &name, "--to", "csv", "-o", "-"]);
        assert!(
            stderr_of(&damaged).contains(&format!("expected an Excel (.{extension}) workbook")),
            "{name}: {}",
            stderr_of(&damaged)
        );
    }
}
