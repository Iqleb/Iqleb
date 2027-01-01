use super::support::*;
use iqleb_core::OnExisting;
use std::path::Path;
#[cfg(windows)]
use std::path::PathBuf;

fn assert_refused(dir: &Path, input: &Path, output: &Path) {
    let error = to_jsonl(input, output, OnExisting::Replace).unwrap_err();
    assert_eq!(
        error.kind(),
        "output-is-input",
        "{} -> {}: {error}",
        input.display(),
        output.display()
    );
    assert_eq!(std::fs::read_to_string(dir.join("data.csv")).unwrap(), CSV);
    assert_eq!(entries(dir), ["data.csv"]);
}

#[test]
fn refuses_the_same_path_and_dotted_spellings_of_it() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("sub");
    std::fs::create_dir(&dir).unwrap();
    let input = csv_in(&dir);

    assert_refused(&dir, &input, &input);
    assert_refused(&dir, &input, &dir.join(".").join("data.csv"));
    assert_refused(&dir, &input, &dir.join("..").join("sub").join("data.csv"));
}

#[cfg(any(windows, target_os = "macos"))]
#[test]
fn refuses_a_spelling_that_differs_only_in_case() {
    let tmp = tempfile::tempdir().unwrap();
    let input = csv_in(tmp.path());

    assert_refused(tmp.path(), &input, &tmp.path().join("DATA.CSV"));
}

#[cfg(windows)]
#[test]
fn refuses_windows_spellings_of_the_input() {
    let tmp = tempfile::tempdir().unwrap();
    let input = csv_in(tmp.path());
    let plain = input.to_string_lossy().into_owned();
    let verbatim = input.canonicalize().unwrap();

    let slashed = PathBuf::from(plain.replace('\\', "/"));
    for output in [
        verbatim.clone(),
        slashed.clone(),
        PathBuf::from(format!("{plain}.")),
        PathBuf::from(format!("{plain} ")),
        PathBuf::from(format!("{plain}. .")),
    ] {
        assert_refused(tmp.path(), &input, &output);
    }
    assert_refused(tmp.path(), &verbatim, &input);
    assert_refused(tmp.path(), &slashed, &input);
    assert_refused(tmp.path(), &verbatim, &verbatim);
}
