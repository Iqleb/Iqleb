use crate::common::{convert_in as run, stderr_of, stdout_of, write_file};

const CSV: &str = "a,b\n1,2\n";

fn fixture() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join("in")).unwrap();
    std::fs::create_dir_all(root.join("other")).unwrap();
    write_file(root, "in/a.csv", CSV);
    write_file(root, "in/b.csv", CSV);
    dir
}

fn assert_refused_like_a_real_run(args: &[&str]) {
    let planned = fixture();
    let real = fixture();
    let dry = run(planned.path(), &[args, &["--dry-run"]].concat());
    let actual = run(real.path(), args);
    assert_eq!(actual.status.code(), Some(1), "{args:?}");
    assert_eq!(dry.status.code(), Some(1), "{args:?}: {}", stdout_of(&dry));
    let expected = stderr_of(&actual);
    let text = stdout_of(&dry) + &stderr_of(&dry);
    assert!(
        text.contains(expected.trim_end()),
        "{args:?}: {text} vs {expected}"
    );
    assert!(text.contains("0 would convert, "), "{args:?}: {text}");
    assert!(!text.contains("(would convert)"), "{args:?}: {text}");
}

#[test]
fn a_missing_folder_for_an_explicit_output_is_refused() {
    assert_refused_like_a_real_run(&["in/a.csv", "-o", "res/dir/x.parquet"]);
}

#[test]
fn a_missing_folder_for_a_planned_output_dir_is_fine() {
    let dir = fixture();
    let output = run(
        dir.path(),
        &["in/a.csv", "--output-dir", "res/dir", "--dry-run"],
    );
    assert_eq!(output.status.code(), Some(0), "{}", stderr_of(&output));
    assert!(!dir.path().join("res").exists());
}

#[test]
fn an_existing_directory_as_output_is_refused() {
    assert_refused_like_a_real_run(&["in/a.csv", "-o", "other"]);
}

#[cfg(unix)]
#[test]
fn a_device_as_output_is_refused() {
    assert_refused_like_a_real_run(&["in/a.csv", "-o", "/dev/null"]);
}

#[cfg(unix)]
#[test]
fn a_symbolic_link_as_output_is_refused() {
    let planned = fixture();
    let real = fixture();
    for dir in [&planned, &real] {
        write_file(dir.path(), "target.parquet", "x");
        std::os::unix::fs::symlink("target.parquet", dir.path().join("link.parquet")).unwrap();
    }
    let args = ["in/a.csv", "-o", "link.parquet"];
    let dry = run(planned.path(), &[&args[..], &["--dry-run"]].concat());
    let actual = run(real.path(), &args);
    assert_eq!(actual.status.code(), Some(1));
    assert_eq!(dry.status.code(), Some(1), "{}", stdout_of(&dry));
    assert!(stdout_of(&dry).contains(stderr_of(&actual).trim_end()));
}

#[test]
fn skip_existing_still_skips_a_non_regular_output() {
    let dir = fixture();
    let output = run(
        dir.path(),
        &["in/a.csv", "-o", "other", "--skip-existing", "--dry-run"],
    );
    assert_eq!(output.status.code(), Some(0), "{}", stderr_of(&output));
    assert!(stdout_of(&output).contains("would skip: already exists"));
}

#[test]
fn an_output_dir_that_is_a_file_refuses_every_input() {
    assert_refused_like_a_real_run(&["in/a.csv", "--output-dir", "in/b.csv"]);
    assert_refused_like_a_real_run(&["in/a.csv", "in/b.csv", "--output-dir", "in/b.csv"]);
}

#[test]
fn an_output_dir_under_a_file_creates_nothing() {
    let dir = fixture();
    let output = run(
        dir.path(),
        &["in/a.csv", "--output-dir", "in/b.csv/sub", "--dry-run"],
    );
    assert_eq!(output.status.code(), Some(1));
    assert!(!dir.path().join("in/b.csv/sub").exists());
}

#[test]
fn a_file_as_the_folder_of_an_explicit_output_is_refused() {
    assert_refused_like_a_real_run(&["in/a.csv", "-o", "in/b.csv/x.parquet"]);
}
