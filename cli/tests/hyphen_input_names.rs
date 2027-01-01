use crate::common::{run_in as run, stderr_of, write_file};

fn dir_with_hyphen_files() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "-5.csv", "a,b\n1,2\n");
    write_file(dir.path(), "-x.csv", "a,b\n1,2\n");
    write_file(dir.path(), "d.csv", "a,b\n1,2\n");
    dir
}

#[test]
fn bare_hyphen_name_is_an_unknown_argument() {
    let dir = dir_with_hyphen_files();
    for name in ["-5", "-x.csv", "-5.csv"] {
        let output = run(dir.path(), &["convert", name]);
        assert_eq!(output.status.code(), Some(2), "{name}");
        assert!(
            stderr_of(&output).starts_with("error: unexpected argument"),
            "{name}"
        );
    }
}

#[test]
fn double_hyphen_and_dot_slash_reach_the_file() {
    let dir = dir_with_hyphen_files();
    for args in [
        ["convert", "./-x.csv", "--dry-run"],
        ["convert", "--", "-x.csv"],
    ] {
        let output = run(dir.path(), &args);
        assert_eq!(
            output.status.code(),
            Some(0),
            "{args:?}: {}",
            stderr_of(&output)
        );
    }
}

#[test]
fn number_option_value_does_not_make_a_following_file_positional_flag() {
    let dir = dir_with_hyphen_files();
    let output = run(dir.path(), &["convert", "--quality", "50", "-5.csv"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(stderr_of(&output).starts_with("error: unexpected argument"));
}
