use crate::common::{convert_in as run, stderr_of, stdout_of, write_file};
use serde_json::Value;
use std::path::Path;

const CSV: &str = "a,b\n1,2\n";
const PROSE: &str = "Hello world.\n\nSecond paragraph.\n";

fn plan(dir: &Path, args: &[&str]) -> Value {
    let output = run(dir, &[args, &["--dry-run", "--json"]].concat());
    serde_json::from_slice(&output.stdout)
        .unwrap_or_else(|error| panic!("{error}: {}", stdout_of(&output)))
}

fn statuses(plan: &Value) -> Vec<&str> {
    plan["results"]
        .as_array()
        .unwrap()
        .iter()
        .map(|result| result["status"].as_str().unwrap())
        .collect()
}

fn errors(plan: &Value) -> Vec<&str> {
    plan["results"]
        .as_array()
        .unwrap()
        .iter()
        .map(|result| result["error"].as_str().unwrap())
        .collect()
}

#[test]
fn a_verify_refusal_of_one_input_refuses_the_whole_batch() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "a.csv", CSV);
    write_file(dir.path(), "notes.txt", PROSE);
    let args = ["a.csv", "notes.txt", "--verify"];
    let planned = plan(dir.path(), &args);
    assert_eq!(statuses(&planned), ["refused", "refused"]);
    let real = run(dir.path(), &args);
    assert_eq!(real.status.code(), Some(1));
    assert!(errors(&planned)[0].contains(stderr_of(&real).trim_end()));
    assert_eq!(errors(&planned)[0], errors(&planned)[1]);
    assert!(!dir.path().join("a.parquet").exists());
}

#[test]
fn a_verify_refusal_beats_skip_existing() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "a.csv", CSV);
    write_file(dir.path(), "a.parquet", "occupied");
    write_file(dir.path(), "notes.txt", PROSE);
    let planned = plan(
        dir.path(),
        &["a.csv", "notes.txt", "--verify", "--skip-existing"],
    );
    assert_eq!(statuses(&planned), ["refused", "refused"]);
}

#[test]
fn a_verify_refusal_comes_before_an_output_collision() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "c.csv", CSV);
    write_file(dir.path(), "c.tsv", "a\tb\n1\t2\n");
    write_file(dir.path(), "notes.txt", PROSE);
    let args = ["c.csv", "c.tsv", "notes.txt", "--verify"];
    let planned = plan(dir.path(), &args);
    assert_eq!(statuses(&planned), ["refused", "refused", "refused"]);
    let real = run(dir.path(), &args);
    assert!(errors(&planned)[0].contains(stderr_of(&real).trim_end()));
}

#[test]
fn without_verify_the_mixed_batch_is_planned_as_before() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "a.csv", CSV);
    write_file(dir.path(), "notes.txt", PROSE);
    let planned = plan(dir.path(), &["a.csv", "notes.txt"]);
    assert_eq!(statuses(&planned), ["would_convert", "would_convert"]);
    let verifiable = plan(dir.path(), &["a.csv", "--verify"]);
    assert_eq!(statuses(&verifiable), ["would_convert"]);
}

fn name_too_long() -> String {
    let code = if cfg!(windows) {
        123
    } else if cfg!(any(target_os = "linux", target_os = "android")) {
        36
    } else {
        63
    };
    std::io::Error::from_raw_os_error(code).to_string()
}

fn long_input(dir: &Path, stem: &str) -> String {
    let name = format!("{stem}.csv");
    write_file(dir, &name, CSV);
    name
}

#[test]
fn an_output_name_over_255_bytes_is_refused_like_a_real_run() {
    let dir = tempfile::tempdir().unwrap();
    let input = long_input(dir.path(), &"b".repeat(250));
    let planned = plan(dir.path(), &[&input]);
    assert_eq!(statuses(&planned), ["refused"]);
    let real = run(dir.path(), &[&input]);
    assert_eq!(real.status.code(), Some(1));
    assert!(errors(&planned)[0].contains(&name_too_long()), "{planned}");
    assert!(stderr_of(&real).contains(errors(&planned)[0]));
}

#[test]
fn the_name_limit_is_255_bytes_or_windows_utf16_units_not_characters() {
    let dir = tempfile::tempdir().unwrap();
    let (letter, over, under) = if cfg!(windows) {
        ("😀", 124, 123)
    } else if cfg!(target_os = "macos") {
        ("é", 248, 124)
    } else {
        ("é", 124, 119)
    };
    for (stem, status, code) in [
        ("c".repeat(247), "would_convert", 0),
        (letter.repeat(over), "refused", 1),
        (letter.repeat(under), "would_convert", 0),
    ] {
        let input = long_input(dir.path(), &stem);
        assert_eq!(statuses(&plan(dir.path(), &[&input])), [status], "{stem}");
        let real = run(dir.path(), &[&input]);
        assert_eq!(real.status.code(), Some(code), "{stem}");
    }
}

#[cfg(unix)]
fn read_only_folder(dir: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    let ro = dir.join("ro");
    std::fs::create_dir(&ro).unwrap();
    std::fs::set_permissions(&ro, std::fs::Permissions::from_mode(0o555)).unwrap();
    let privileged = std::fs::File::create(ro.join("probe")).is_ok();
    if privileged {
        std::fs::remove_file(ro.join("probe")).unwrap();
    }
    privileged
}

#[cfg(unix)]
#[test]
fn a_read_only_output_dir_is_refused_without_touching_it() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "a.csv", CSV);
    let privileged = read_only_folder(dir.path());
    let args = ["a.csv", "--output-dir", "ro"];
    let planned = plan(dir.path(), &args);
    assert_eq!(statuses(&planned), ["refused"]);
    assert!(
        errors(&planned)[0].contains("Permission denied"),
        "{planned}"
    );
    assert!(std::fs::read_dir(dir.path().join("ro"))
        .unwrap()
        .next()
        .is_none());
    if !privileged {
        let real = run(dir.path(), &args);
        assert!(stderr_of(&real).contains(errors(&planned)[0]));
    }
    std::fs::set_permissions(
        dir.path().join("ro"),
        std::fs::Permissions::from_mode(0o755),
    )
    .unwrap();
}

fn every_pair_gives_the_real_run_reason(input: &str, problems: &[&[&str]]) {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "b.tsv", "x\ty\n1\t2\n");
    write_file(dir.path(), "notes.txt", PROSE);
    write_file(dir.path(), "blocker", "file");
    std::fs::create_dir(dir.path().join("outdir")).unwrap();
    for (index, first) in problems.iter().enumerate() {
        for second in &problems[index + 1..] {
            if first.contains(&"-o") && second.contains(&"--output-dir")
                || second.contains(&"-o") && first.contains(&"--output-dir")
            {
                continue;
            }
            for pair in [[*first, *second], [*second, *first]] {
                let mut args = vec![input];
                args.extend(pair.concat());
                let planned = plan(dir.path(), &args);
                let real = run(dir.path(), &args);
                assert_eq!(real.status.code(), Some(1), "{args:?}");
                assert_eq!(statuses(&planned), ["refused"], "{args:?}");
                assert_eq!(errors(&planned)[0], stderr_of(&real).trim_end(), "{args:?}");
            }
        }
    }
}

#[test]
fn tabular_input_with_two_problems_gives_the_single_run_reason() {
    every_pair_gives_the_real_run_reason(
        "b.tsv",
        &[
            &["--sheet", "3"],
            &["--to", "jpg"],
            &["-o", "outdir/"],
            &["--max-size", "1KB"],
            &["--output-dir", "blocker"],
        ],
    );
}

#[test]
fn document_input_with_two_problems_gives_the_single_run_reason() {
    every_pair_gives_the_real_run_reason(
        "notes.txt",
        &[
            &["--sheet", "3"],
            &["--verify"],
            &["--fail-on-loss"],
            &["-o", "outdir/"],
            &["--max-size", "1KB"],
            &["--output-dir", "blocker"],
            &["--to", "jpg"],
        ],
    );
}

#[test]
fn an_output_dir_name_over_255_bytes_refuses_every_input() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "a.csv", CSV);
    write_file(dir.path(), "b.csv", CSV);
    let long = "ü".repeat(300);
    let nested = format!("fine/{long}");
    let just_over = "ü".repeat(if cfg!(any(windows, target_os = "macos")) {
        256
    } else {
        128
    });
    for output_dir in [long.as_str(), nested.as_str(), just_over.as_str()] {
        let args = ["a.csv", "b.csv", "--output-dir", output_dir];
        let planned = plan(dir.path(), &args);
        assert_eq!(statuses(&planned), ["refused", "refused"]);
        let real = run(dir.path(), &args);
        assert_eq!(real.status.code(), Some(1));
        assert_eq!(errors(&planned)[0], stderr_of(&real).trim_end());
        assert!(!dir.path().join("fine").exists());
    }
    let fits = format!("{}a", "ü".repeat(127));
    let args = ["a.csv", "--output-dir", fits.as_str()];
    assert_eq!(statuses(&plan(dir.path(), &args)), ["would_convert"]);
}

#[cfg(unix)]
#[test]
fn a_deep_output_dir_of_ordinary_names_is_planned_like_the_real_run() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "a.csv", CSV);
    let deep = vec!["a".repeat(170); 5].join("/");
    std::fs::create_dir_all(dir.path().join(&deep)).unwrap();
    let args = ["a.csv", "--output-dir", deep.as_str()];
    assert_eq!(statuses(&plan(dir.path(), &args)), ["would_convert"]);
    assert_eq!(run(dir.path(), &args).status.code(), Some(0));
}

#[cfg(unix)]
#[test]
fn a_bare_output_name_is_checked_against_the_current_folder() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "a.csv", CSV);
    std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o555)).unwrap();
    let planned = plan(dir.path(), &["a.csv"]);
    std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(statuses(&planned), ["refused"]);
    assert!(errors(&planned)[0].contains("Failed while writing '.': Permission denied"));
}
