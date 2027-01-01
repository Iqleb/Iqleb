use std::path::Path;

use crate::common::{run_on, run_with_stdin, stderr_of};

const NO_TITLE: &[u8] = b"Some *text*.\n";

fn from_stdin(from: &str, output: &Path) {
    let path = output.to_str().unwrap();
    let run = run_with_stdin(&["convert", "-", "--from", from, "-o", path], NO_TITLE);
    assert!(run.status.success(), "{from}: {}", stderr_of(&run));
}

fn title_in(epub: &Path) -> String {
    let run = run_on(&["convert", "--to", "html"], epub);
    assert!(run.status.success(), "{}", stderr_of(&run));
    let html = std::fs::read_to_string(epub.with_extension("html")).unwrap();
    let (_, rest) = html.split_once("<title>").unwrap();
    rest.split_once("</title>").unwrap().0.to_owned()
}

#[test]
fn html_made_from_standard_input_is_titled_document() {
    let directory = tempfile::tempdir().unwrap();
    let output = directory.path().join("d.html");
    for from in ["md", "txt", "rst"] {
        from_stdin(from, &output);
        let file = std::fs::read(&output).unwrap();
        let html = String::from_utf8_lossy(&file).into_owned();
        assert!(html.contains("<title>Document</title>"), "{from}: {html}");

        let args = ["convert", "-", "--from", from, "--to", "html", "-o", "-"];
        let piped = run_with_stdin(&args, NO_TITLE);
        assert!(piped.stdout == file, "{from}: {}", stderr_of(&piped));
        std::fs::remove_file(&output).unwrap();
    }
}

#[test]
fn an_epub_made_from_standard_input_is_titled_document_and_repeats_its_bytes() {
    let directory = tempfile::tempdir().unwrap();
    let (first, second) = (
        directory.path().join("a.epub"),
        directory.path().join("b.epub"),
    );
    from_stdin("md", &first);
    from_stdin("md", &second);
    assert_eq!(title_in(&first), "Document");
    assert!(std::fs::read(&first).unwrap() == std::fs::read(&second).unwrap());
}

#[test]
fn a_file_converted_by_its_path_keeps_its_name_as_the_title() {
    let directory = tempfile::tempdir().unwrap();
    let source = directory.path().join("minutes.md");
    std::fs::write(&source, NO_TITLE).unwrap();
    for to in ["html", "epub"] {
        let run = run_on(&["convert", "--to", to], &source);
        assert!(run.status.success(), "{}", stderr_of(&run));
    }
    let html = std::fs::read_to_string(source.with_extension("html")).unwrap();
    assert!(html.contains("<title>minutes</title>"), "{html}");
    let epub = directory.path().join("other.epub");
    std::fs::rename(source.with_extension("epub"), &epub).unwrap();
    assert_eq!(title_in(&epub), "minutes");
}
