use super::{convert, page_count};
use crate::common::{stderr_of, write_file};
use crate::images_support::{animation_fixtures, tiff_fixtures};

#[test]
fn every_tiff_page_becomes_a_pdf_page() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "scan.tif", tiff_fixtures::multipage_tiff());
    let output = convert(&["--to", "pdf"], &[&input]);
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert_eq!(page_count(&dir.path().join("scan.pdf")), 3);
}

#[test]
fn an_animation_puts_its_first_frame_in_the_pdf_and_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "anim.gif", animation_fixtures::disposal_gif());
    let output = convert(&["--to", "pdf"], &[&input]);
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert_eq!(page_count(&dir.path().join("anim.pdf")), 1);
    assert!(
        stderr_of(&output).contains("--page all"),
        "{}",
        stderr_of(&output)
    );
}

#[test]
fn page_all_writes_every_frame_into_one_pdf_instead_of_fanning_out() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "anim.gif", animation_fixtures::disposal_gif());
    let pdf = dir.path().join("frames.pdf");
    let output = convert(&["--page", "all", "-o", pdf.to_str().unwrap()], &[&input]);
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert_eq!(page_count(&pdf), 5);
    assert!(!dir.path().join("anim-1.pdf").exists());
}
