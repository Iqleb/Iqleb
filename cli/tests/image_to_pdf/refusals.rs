use super::{assert_refused, convert, picture};
use crate::common::{stderr_of, stdout_of};

#[test]
fn pdf_layout_flags_are_refused_off_pdf_output() {
    let dir = tempfile::tempdir().unwrap();
    let input = picture(dir.path(), "photo.png", 40, 20);
    assert_refused(
        &convert(&["--page-size", "a4"], &[&input]),
        "--page-size and --margin only apply to PDF output",
    );
    assert_refused(
        &convert(&["--to", "jpg", "--margin", "5"], &[&input]),
        "--page-size and --margin only apply to PDF output",
    );
    let wide = convert(&["--to", "pdf", "--margin", "51"], &[&input]);
    assert_eq!(wide.status.code(), Some(2), "{}", stderr_of(&wide));
    assert!(!dir.path().join("photo.pdf").exists());
}

#[test]
fn a_pdf_cannot_be_streamed_to_stdout() {
    let dir = tempfile::tempdir().unwrap();
    let input = picture(dir.path(), "photo.png", 40, 20);
    let output = convert(&["--to", "pdf", "-o", "-"], &[&input]);
    assert_eq!(output.status.code(), Some(1), "{}", stderr_of(&output));
    assert!(stdout_of(&output).is_empty());
}
