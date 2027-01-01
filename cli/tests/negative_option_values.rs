use crate::common::{run_in as run, stderr_of, write_file};

fn assert_spaced_matches_equals(flag: &str, value: &str) {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "d.csv", "a,b\n1,2\n");
    let joined = format!("{flag}={value}");
    let equals = run(dir.path(), &["convert", "d.csv", joined.as_str()]);
    let spaced = run(dir.path(), &["convert", "d.csv", flag, value]);
    let spaced_first = run(dir.path(), &["convert", flag, value, "d.csv"]);
    let expected = format!("error: invalid value '{value}' for '");
    assert_eq!(equals.status.code(), Some(2), "{joined}");
    assert!(stderr_of(&equals).starts_with(&expected), "{joined}");
    for (label, output) in [("after", spaced), ("before", spaced_first)] {
        assert_eq!(output.status.code(), Some(2), "{flag} {value} {label}");
        assert!(output.stdout.is_empty(), "{flag} {value} {label}");
        assert_eq!(
            stderr_of(&output),
            stderr_of(&equals),
            "{flag} {value} {label}"
        );
    }
}

#[test]
fn a_negative_value_matches_the_equals_form() {
    for (flag, value) in [
        ("--quality", "-5"),
        ("--quality", "-5.5"),
        ("--margin", "-1"),
        ("--jobs", "-1"),
        ("--row-group-size", "-1"),
        ("--max-size", "-1"),
    ] {
        assert_spaced_matches_equals(flag, value);
    }
}

#[test]
fn short_jobs_negative_value_matches_the_equals_form() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "d.csv", "a,b\n1,2\n");
    let equals = run(dir.path(), &["convert", "d.csv", "-j=-1"]);
    let spaced = run(dir.path(), &["convert", "d.csv", "-j", "-1"]);
    assert_eq!(spaced.status.code(), Some(2));
    assert!(spaced.stdout.is_empty());
    assert_eq!(stderr_of(&spaced), stderr_of(&equals));
}

#[test]
fn non_numeric_hyphen_value_keeps_the_unknown_argument_refusal() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "d.csv", "a,b\n1,2\n");
    for flag in [
        "--quality",
        "--margin",
        "--jobs",
        "-j",
        "--row-group-size",
        "--max-size",
    ] {
        let output = run(dir.path(), &["convert", "d.csv", flag, "-x"]);
        assert_eq!(output.status.code(), Some(2), "{flag}");
        assert!(
            stderr_of(&output).starts_with("error: unexpected argument '-x' found"),
            "{flag}"
        );
    }
}
