use crate::common;
use crate::images_support::{animation_fixtures, flat, multipage_tiff, write_image};

use common::{convert_in as run, listing, stderr_of, stdout_of, write_file};
use serde_json::Value;
use std::path::Path;

const CORE_FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../core/tests/fixtures");

fn plan(dir: &Path, args: &[&str]) -> Value {
    let output = run(dir, &[args, &["--dry-run", "--json"]].concat());
    serde_json::from_slice(&output.stdout)
        .unwrap_or_else(|error| panic!("{error}: {}{}", stdout_of(&output), stderr_of(&output)))
}

fn results(plan: &Value) -> &Vec<Value> {
    plan["results"].as_array().unwrap()
}

fn workbook(dir: &Path, name: &str, sheets: &[(&str, bool)]) {
    let mut book = rust_xlsxwriter::Workbook::new();
    for (sheet, filled) in sheets {
        let worksheet = book.add_worksheet().set_name(*sheet).unwrap();
        if *filled {
            worksheet.write_string(0, 0, "id").unwrap();
            worksheet.write_number(1, 0, 1.0).unwrap();
        }
    }
    book.save(dir.join(name)).unwrap();
}

fn database(dir: &Path, name: &str) {
    let connection = rusqlite::Connection::open(dir.join(name)).unwrap();
    connection
        .execute_batch(
            "create table people(id integer, name text);
             insert into people values (1, 'a');
             create table notes(id integer);
             insert into notes values (2);
             create table empty_table(id integer);",
        )
        .unwrap();
}

fn copy_fixture(dir: &Path, from: &str, name: &str) {
    std::fs::copy(Path::new(CORE_FIXTURES).join(from), dir.join(name)).unwrap();
}

fn fixture() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    workbook(
        root,
        "book.xlsx",
        &[("people", true), ("notes", true), ("blank", false)],
    );
    workbook(root, "clash.xlsx", &[("a<b", true), ("a>b", true)]);
    database(root, "data.sqlite");
    write_file(root, "anim.gif", animation_fixtures::disposal_gif());
    write_file(root, "anim.png", animation_fixtures::apng());
    multipage_tiff(root, "scan.tiff");
    write_image(root, "one.png", &flat(4, [10, 0, 0, 255]));
    write_image(root, "two.png", &flat(4, [200, 0, 0, 255]));
    write_file(root, "notes.txt", "plain\n");
    write_file(root, "a.csv", "a,b\n1,2\n");
    write_file(root, "empty.png", "");
    write_file(root, "weird.xyz", "x");
    write_file(root, "taken.pdf", "x");
    #[cfg(unix)]
    std::os::unix::fs::symlink("one.png", root.join("link.pdf")).unwrap();
    copy_fixture(root, "people.ods", "people.ods");
    copy_fixture(root, "hidden-sheets/hidden_first.xls", "hidden.xls");
    copy_fixture(root, "xlsb/one_damaged_sheet.xlsb", "damaged.xlsb");
    dir
}

fn real_status(plan: &str, real: &str, tolerate_data_failures: bool) -> bool {
    matches!(
        (plan, real),
        ("would_convert", "converted" | "skipped")
            | ("would_skip", "skipped")
            | ("refused", "failed")
    ) || (tolerate_data_failures && (plan, real) == ("would_convert", "failed"))
}

fn disagreement(args: &[&str]) -> Option<String> {
    disagreement_with(args, false)
}

fn disagreement_with(args: &[&str], tolerate_data_failures: bool) -> Option<String> {
    let planned = fixture();
    let actual = fixture();
    let dry = run(planned.path(), &[args, &["--dry-run", "--json"]].concat());
    let real = run(actual.path(), &[args, &["--json"]].concat());
    if dry.status.code() != real.status.code() && !tolerate_data_failures {
        return Some(format!(
            "exit {:?} vs {:?}: {}{}",
            dry.status.code(),
            real.status.code(),
            stderr_of(&dry),
            stderr_of(&real)
        ));
    }
    let Ok(plan) = serde_json::from_slice::<Value>(&dry.stdout) else {
        return (stderr_of(&dry) != stderr_of(&real))
            .then(|| format!("{} vs {}", stderr_of(&dry), stderr_of(&real)));
    };
    let Ok(done) = serde_json::from_slice::<Value>(&real.stdout) else {
        return results(&plan)
            .iter()
            .find(|result| result["status"] != "refused")
            .map(|result| format!("plan {result} vs refusal {}", stderr_of(&real)));
    };
    let (plan, done) = (results(&plan), done["results"].as_array().unwrap());
    if plan.len() != done.len() {
        return Some(format!("{} entries vs {}", plan.len(), done.len()));
    }
    plan.iter().zip(done).find_map(|(planned, real)| {
        let agrees = real_status(
            planned["status"].as_str().unwrap(),
            real["status"].as_str().unwrap(),
            tolerate_data_failures,
        ) && (planned["status"] != "refused"
            || real["error"]
                .as_str()
                .unwrap()
                .contains(planned["error"].as_str().unwrap()))
            && (planned["output"].is_null()
                || real["output"].is_null()
                || planned["output"] == real["output"]);
        (!agrees).then(|| format!("plan {planned} vs real {real}"))
    })
}

#[test]
fn an_xlsx_fan_out_plan_lists_every_sheet_and_its_output() {
    let dir = fixture();
    let before = listing(dir.path());
    let planned = plan(dir.path(), &["book.xlsx", "--sheet", "all", "--to", "csv"]);
    assert_eq!(planned["total"], 3);
    let parts: Vec<(&str, &str, &str)> = results(&planned)
        .iter()
        .map(|result| {
            (
                result["part"].as_str().unwrap(),
                result["unit"].as_str().unwrap(),
                result["output"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        parts,
        [
            ("people", "sheet", "book-people.csv"),
            ("notes", "sheet", "book-notes.csv"),
            ("blank", "sheet", "book-blank.csv"),
        ]
    );
    for result in results(&planned) {
        assert_eq!(result["status"], "would_convert");
        assert_eq!(result["blank"], "unknown until read");
        assert_eq!(result["input"], "book.xlsx");
    }
    assert_eq!(before, listing(dir.path()));
}

#[test]
fn the_text_plan_names_each_part_and_marks_blank_as_unknown() {
    let dir = fixture();
    let output = run(
        dir.path(),
        &["book.xlsx", "--sheet", "all", "--to", "csv", "--dry-run"],
    );
    assert_eq!(output.status.code(), Some(0), "{}", stderr_of(&output));
    assert_eq!(
        stdout_of(&output),
        "book.xlsx [sheet 'people'] → book-people.csv (would convert; blank: unknown until read)\n\
         book.xlsx [sheet 'notes'] → book-notes.csv (would convert; blank: unknown until read)\n\
         book.xlsx [sheet 'blank'] → book-blank.csv (would convert; blank: unknown until read)\n\
         3 would convert, 0 would skip, 0 refused (dry run: nothing was written)\n"
    );
}

#[test]
fn image_frames_are_listed_without_the_blank_marker() {
    let dir = fixture();
    let planned = plan(dir.path(), &["scan.tiff", "--page", "all", "--to", "png"]);
    assert!(results(&planned).len() > 1);
    for (index, result) in results(&planned).iter().enumerate() {
        assert_eq!(result["unit"], "frame");
        assert_eq!(result["part"], (index + 1).to_string());
        assert!(result["blank"].is_null());
    }
}

#[test]
fn a_sqlite_plan_lists_tables() {
    let dir = fixture();
    let planned = plan(
        dir.path(),
        &["data.sqlite", "--table", "all", "--to", "csv"],
    );
    let units: Vec<&str> = results(&planned)
        .iter()
        .map(|result| result["unit"].as_str().unwrap())
        .collect();
    assert_eq!(units, ["table", "table", "table"]);
}

#[test]
fn plans_agree_with_real_runs_for_every_fan_out_format() {
    let mut found = Vec::new();
    let cases: [&[&str]; 16] = [
        &["book.xlsx", "--sheet", "all", "--to", "csv"],
        &["book.xlsx", "--sheet", "all", "--to", "parquet"],
        &[
            "book.xlsx",
            "--sheet",
            "all",
            "--to",
            "csv",
            "--skip-existing",
        ],
        &[
            "book.xlsx",
            "--sheet",
            "all",
            "--to",
            "csv",
            "--output-dir",
            "out",
        ],
        &["book.xlsx", "--sheet", "all", "--to", "csv", "-o", "x.csv"],
        &["hidden.xls", "--sheet", "all", "--to", "csv"],
        &["people.ods", "--sheet", "all", "--to", "csv"],
        &["data.sqlite", "--table", "all", "--to", "csv"],
        &["anim.gif", "--page", "all", "--to", "png"],
        &["anim.png", "--page", "all", "--to", "png"],
        &["scan.tiff", "--page", "all", "--to", "png"],
        &["scan.tiff", "--page", "all", "--to", "pdf"],
        &["clash.xlsx", "--sheet", "all", "--to", "csv"],
        &[
            "book.xlsx",
            "data.sqlite",
            "anim.gif",
            "--sheet",
            "all",
            "--to",
            "csv",
        ],
        &["a.csv", "--sheet", "all"],
        &["notes.txt", "--page", "all"],
    ];
    for args in cases {
        if let Some(message) = disagreement(args) {
            found.push(format!("{args:?}: {message}"));
        }
    }
    assert!(found.is_empty(), "{}", found.join("\n"));
}

#[test]
fn an_xlsb_plan_lists_the_outputs_a_real_run_attempts() {
    let args = ["damaged.xlsb", "--sheet", "all", "--to", "csv"];
    assert_eq!(disagreement_with(&args, true), None);
    let dir = fixture();
    assert_eq!(plan(dir.path(), &args)["would_convert"], 3);
}

#[test]
fn a_fan_out_plan_with_an_existing_output_skips_it_under_skip_existing() {
    let dir = fixture();
    write_file(dir.path(), "book-notes.csv", "taken");
    let args = ["book.xlsx", "--sheet", "all", "--to", "csv"];
    let kept = plan(dir.path(), &[&args[..], &["--skip-existing"]].concat());
    let statuses: Vec<&str> = results(&kept)
        .iter()
        .map(|result| result["status"].as_str().unwrap())
        .collect();
    assert_eq!(statuses, ["would_convert", "would_skip", "would_convert"]);
    let replaced = plan(dir.path(), &args);
    assert_eq!(replaced["would_skip"], 0);
}

#[test]
fn two_sheets_writing_one_file_are_refused_like_the_real_run() {
    let dir = fixture();
    let args = ["clash.xlsx", "--sheet", "all", "--to", "csv"];
    let planned = plan(dir.path(), &args);
    assert_eq!(planned["refused"], 2);
    let real = run(dir.path(), &args);
    assert_eq!(real.status.code(), Some(1));
    assert!(results(&planned)[0]["error"]
        .as_str()
        .unwrap()
        .contains(stderr_of(&real).trim_end()));
}

#[test]
fn an_output_file_with_a_fan_out_is_refused_with_the_real_message() {
    let dir = fixture();
    let args = ["book.xlsx", "--sheet", "all", "-o", "x.csv"];
    let planned = run(dir.path(), &[&args[..], &["--dry-run"]].concat());
    let real = run(dir.path(), &args);
    assert_eq!(planned.status.code(), Some(1));
    assert_eq!(stderr_of(&planned), stderr_of(&real));
    assert!(planned.stdout.is_empty());
}

#[test]
fn a_selector_on_an_input_with_nothing_to_select_is_refused_per_input() {
    let dir = fixture();
    let planned = plan(dir.path(), &["a.csv", "--sheet", "all"]);
    assert_eq!(planned["refused"], 1);
    assert!(results(&planned)[0]["error"]
        .as_str()
        .unwrap()
        .contains("only applies to spreadsheet workbooks"));
    let text = run(dir.path(), &["a.csv", "--sheet", "all", "--dry-run"]);
    assert_eq!(text.status.code(), Some(1));
    assert!(stdout_of(&text).contains("refused"));
}

#[test]
fn a_combine_plan_lists_the_inputs_and_the_one_destination() {
    let dir = fixture();
    let before = listing(dir.path());
    let planned = plan(
        dir.path(),
        &[
            "one.png",
            "two.png",
            "anim.gif",
            "--combine",
            "-o",
            "album.pdf",
        ],
    );
    assert_eq!(planned["total"], 1);
    let only = &results(&planned)[0];
    assert_eq!(only["status"], "would_convert");
    assert_eq!(only["output"], "album.pdf");
    assert_eq!(only["to"], "pdf");
    assert_eq!(only["input"], "one.png");
    assert_eq!(
        only["inputs"],
        serde_json::json!(["one.png", "two.png", "anim.gif"])
    );
    assert_eq!(before, listing(dir.path()));
    let text = run(
        dir.path(),
        &[
            "one.png",
            "two.png",
            "--combine",
            "-o",
            "album.pdf",
            "--dry-run",
        ],
    );
    assert_eq!(
        stdout_of(&text),
        "one.png, two.png → album.pdf (would convert)\n\
         1 would convert, 0 would skip, 0 refused (dry run: nothing was written)\n"
    );
}

#[test]
fn combine_plans_agree_with_real_runs() {
    #[cfg_attr(not(unix), allow(unused_mut))]
    let mut cases: Vec<&[&str]> = vec![
        &["one.png", "two.png", "--combine", "-o", "album.pdf"],
        &["one.png", "--combine", "-o", "album.pdf", "--skip-existing"],
        &["one.png", "notes.txt", "--combine", "-o", "album.pdf"],
        &["one.png", "a.csv", "--combine", "-o", "album.pdf"],
        &["one.png", "--combine", "-o", "one.pdf", "--skip-existing"],
        &["one.png", "--combine", "-o", "nodir/album.pdf"],
        &["one.png", "--combine", "-o", "out/"],
        &["one.png", "--combine", "-o", "notes.txt"],
        &["one.png", "missing.png", "--combine", "-o", "album.pdf"],
        &["scan.tiff", "anim.gif", "--combine", "-o", "album.pdf"],
        &["one.png", "--combine", "-o", "album.pdf/"],
        &[
            "notes.txt",
            "--combine",
            "-o",
            "taken.pdf",
            "--skip-existing",
        ],
        &["weird.xyz", "--combine", "-o", "album.pdf"],
        &["empty.png", "--combine", "-o", "album.pdf"],
        &["one.png", "--combine", "-o", "ro/album.pdf"],
    ];
    #[cfg(unix)]
    cases.push(&["one.png", "--combine", "-o", "link.pdf"]);
    #[cfg(unix)]
    cases.push(&["two.png", "one.png", "--combine", "-o", "link.pdf"]);
    let mut found = Vec::new();
    for args in cases {
        if let Some(message) = disagreement(args) {
            found.push(format!("{args:?}: {message}"));
        }
    }
    assert!(found.is_empty(), "{}", found.join("\n"));
}

#[test]
fn a_combine_plan_with_an_existing_output_follows_the_flags() {
    let dir = fixture();
    write_file(dir.path(), "album.pdf", "taken");
    let args = ["one.png", "--combine", "-o", "album.pdf"];
    let replacing = plan(dir.path(), &[&args[..], &["--overwrite"]].concat());
    assert_eq!(replacing["would_convert"], 1);
    let kept = plan(dir.path(), &[&args[..], &["--skip-existing"]].concat());
    assert_eq!(results(&kept)[0]["status"], "would_skip");
    assert_eq!(
        std::fs::read(dir.path().join("album.pdf")).unwrap(),
        b"taken"
    );
}

#[test]
fn a_single_numeric_selector_carries_no_part() {
    let dir = fixture();
    let planned = plan(dir.path(), &["book.xlsx", "--sheet", "2", "--to", "csv"]);
    let only = &results(&planned)[0];
    assert_eq!(only["status"], "would_convert");
    assert!(only["part"].is_null() && only["unit"].is_null() && only["blank"].is_null());
    let frame = plan(dir.path(), &["scan.tiff", "--page", "2", "--to", "png"]);
    assert!(results(&frame)[0]["part"].is_null());
}

#[test]
fn a_refused_part_still_names_its_sheet() {
    let dir = fixture();
    let planned = plan(dir.path(), &["clash.xlsx", "--sheet", "all", "--to", "csv"]);
    let parts: Vec<&str> = results(&planned)
        .iter()
        .map(|result| result["part"].as_str().unwrap())
        .collect();
    assert_eq!(parts, ["a<b", "a>b"]);
}

#[test]
fn table_and_sheet_parts_name_their_outputs() {
    let dir = fixture();
    let tables = plan(
        dir.path(),
        &["data.sqlite", "--table", "all", "--to", "csv"],
    );
    let named: Vec<(&str, &str, &str)> = results(&tables)
        .iter()
        .map(|result| {
            (
                result["part"].as_str().unwrap(),
                result["output"].as_str().unwrap(),
                result["blank"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        named,
        [
            ("people", "data-people.csv", "unknown until read"),
            ("notes", "data-notes.csv", "unknown until read"),
            ("empty_table", "data-empty_table.csv", "unknown until read"),
        ]
    );
}

#[test]
fn a_combine_plan_has_no_part_fields() {
    let dir = fixture();
    let planned = plan(dir.path(), &["one.png", "--combine", "-o", "album.pdf"]);
    let only = &results(&planned)[0];
    assert!(only["part"].is_null() && only["unit"].is_null() && only["blank"].is_null());
}

#[test]
fn a_combine_separator_refusal_has_no_output_and_the_real_message() {
    let dir = fixture();
    let args = ["one.png", "--combine", "-o", "album.pdf/"];
    let planned = plan(dir.path(), &args);
    let only = &results(&planned)[0];
    assert_eq!(only["status"], "refused");
    assert!(only["output"].is_null());
    let real = run(dir.path(), &args);
    assert!(only["error"]
        .as_str()
        .unwrap()
        .contains(stderr_of(&real).trim_end()));
}
