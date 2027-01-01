use super::*;

fn spinner_message_after_combining(to: OutputFormat, output_name: &str) -> String {
    let dir = tempfile::tempdir().unwrap();
    let inputs: Vec<PathBuf> = [16, 32]
        .iter()
        .map(|&side| {
            let path = dir.path().join(format!("{side}.png"));
            image::RgbImage::new(side, side).save(&path).unwrap();
            path
        })
        .collect();
    let options = ConvertOptions {
        to,
        ..ConvertOptions::default()
    };
    let bar = ProgressBar::hidden();
    combine_with_progress(
        &inputs,
        &dir.path().join(output_name),
        &options,
        IfExists::Refuse,
        &bar,
    )
    .unwrap();
    bar.message()
}

#[test]
fn combining_images_into_a_pdf_sets_the_spinner_message_to_the_written_percentage() {
    assert_eq!(
        spinner_message_after_combining(OutputFormat::Pdf, "album.pdf"),
        "writing PDF · 100%"
    );
}

#[test]
fn combining_images_into_an_icon_sets_the_spinner_message_to_the_written_percentage() {
    assert_eq!(
        spinner_message_after_combining(OutputFormat::Ico, "app.ico"),
        "writing ICO · 100%"
    );
}
