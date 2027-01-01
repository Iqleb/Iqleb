use super::{assert_refused, convert, page_count, pdf_text, picture};
use crate::common::{stderr_of, stdout_of, write_file};
use crate::images_support::tiff_fixtures;

#[test]
fn combine_puts_every_image_into_one_pdf_in_the_given_order() {
    let dir = tempfile::tempdir().unwrap();
    let wide = picture(dir.path(), "b-wide.png", 40, 20);
    let tall = picture(dir.path(), "a-tall.jpg", 20, 40);
    let scan = write_file(dir.path(), "scan.tif", tiff_fixtures::multipage_tiff());
    let pdf = dir.path().join("album.pdf");
    let output = convert(
        &["--combine", "-o", pdf.to_str().unwrap(), "--json"],
        &[&wide, &tall, &scan],
    );
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert_eq!(page_count(&pdf), 5);
    let text = pdf_text(&pdf);
    let wide_box = text.find("/MediaBox [0 0 30 15]").expect("wide page");
    let tall_box = text.find("/MediaBox [0 0 15 30]").expect("tall page");
    assert!(wide_box < tall_box);
    let summary: serde_json::Value = serde_json::from_str(&stdout_of(&output)).unwrap();
    assert_eq!(summary["converted"], 1);
    assert_eq!(summary["results"][0]["inputs"].as_array().unwrap().len(), 3);
    assert_eq!(summary["results"][0]["document"]["pages"], 5);
    assert_eq!(summary["results"][0]["document"]["fidelity"], "image-pages");
}

#[test]
fn combine_skips_an_existing_pdf_when_asked() {
    let dir = tempfile::tempdir().unwrap();
    let input = picture(dir.path(), "photo.png", 40, 20);
    let pdf = write_file(dir.path(), "album.pdf", "keep me");
    let output = convert(
        &["--combine", "-o", pdf.to_str().unwrap(), "--skip-existing"],
        &[&input],
    );
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert!(stdout_of(&output).contains("skipped: already exists"));
    assert_eq!(std::fs::read_to_string(&pdf).unwrap(), "keep me");
}

#[test]
fn combine_refuses_a_non_image_input_without_writing() {
    let dir = tempfile::tempdir().unwrap();
    let image = picture(dir.path(), "photo.png", 40, 20);
    let csv = write_file(dir.path(), "data.csv", "a\n1\n");
    let pdf = dir.path().join("album.pdf");
    let output = convert(&["--combine", "-o", pdf.to_str().unwrap()], &[&image, &csv]);
    assert_eq!(output.status.code(), Some(1), "{}", stderr_of(&output));
    assert!(!pdf.exists());
}

#[test]
fn combine_needs_a_pdf_destination() {
    let dir = tempfile::tempdir().unwrap();
    let input = picture(dir.path(), "photo.png", 40, 20);
    let png = dir.path().join("album.png");
    assert_refused(
        &convert(&["--combine", "-o", png.to_str().unwrap()], &[&input]),
        "-o must name a .pdf file",
    );
    let pdf = dir.path().join("album.pdf");
    assert_refused(
        &convert(
            &["--combine", "-o", pdf.to_str().unwrap(), "--to", "png"],
            &[&input],
        ),
        "--to must be pdf, ico or icns or left out",
    );
    let missing = convert(&["--combine"], &[&input]);
    assert_eq!(missing.status.code(), Some(2), "{}", stderr_of(&missing));
}
