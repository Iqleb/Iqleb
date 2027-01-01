use crate::*;

#[test]
fn every_family_has_its_label() {
    assert_eq!(Family::Tabular.label(), "tabular data");
    assert_eq!(Family::Image.label(), "image data");
    assert_eq!(Family::Document.label(), "document content");
    assert_eq!(Family::Presentation.label(), "presentation content");
    assert_eq!(Family::Audio.label(), "audio data");
    assert_eq!(Family::Video.label(), "video data");
    assert_eq!(Family::Subtitle.label(), "subtitle content");
    assert_eq!(Family::Archive.label(), "archive data");
    assert_eq!(Family::Font.label(), "font data");
    assert_eq!(Family::Model.label(), "3D model data");
}

#[test]
fn every_family_is_listed_once_with_one_availability_row() {
    for family in Family::ALL {
        assert_eq!(Family::ALL.iter().filter(|f| **f == family).count(), 1);
        assert_eq!(
            FAMILY_AVAILABILITY
                .iter()
                .filter(|row| row.family == family)
                .count(),
            1,
            "{family:?}"
        );
    }
    assert_eq!(Family::ALL.len(), FAMILY_AVAILABILITY.len());
}

#[test]
fn every_family_registers_an_input_and_an_output_format() {
    for row in FAMILY_AVAILABILITY.iter() {
        assert!(
            row.registered_input && row.registered_output,
            "{:?}",
            row.family
        );
    }
}

#[test]
fn image_tabular_presentation_archive_to_pdf_document_to_tables_and_caption_to_plain_text_are_the_only_family_bridges(
) {
    let bridges: Vec<(Family, OutputFormat)> = Family::ALL
        .into_iter()
        .flat_map(|from| OutputFormat::ALL.map(|to| (from, to)))
        .filter(|&(from, to)| is_family_bridge(from, to))
        .collect();
    assert_eq!(
        bridges,
        [
            (Family::Tabular, OutputFormat::Markdown),
            (Family::Tabular, OutputFormat::Pdf),
            (Family::Image, OutputFormat::Pdf),
            (Family::Document, OutputFormat::Parquet),
            (Family::Document, OutputFormat::Arrow),
            (Family::Document, OutputFormat::Csv),
            (Family::Document, OutputFormat::Tsv),
            (Family::Document, OutputFormat::Psv),
            (Family::Document, OutputFormat::Json),
            (Family::Document, OutputFormat::Jsonl),
            (Family::Document, OutputFormat::Xlsx),
            (Family::Document, OutputFormat::Ods),
            (Family::Document, OutputFormat::Pptx),
            (Family::Presentation, OutputFormat::Png),
            (Family::Presentation, OutputFormat::Jpeg),
            (Family::Presentation, OutputFormat::Pdf),
            (Family::Video, OutputFormat::Wav),
            (Family::Video, OutputFormat::Aiff),
            (Family::Video, OutputFormat::Flac),
            (Family::Video, OutputFormat::M4a),
            (Family::Video, OutputFormat::Caf),
            (Family::Video, OutputFormat::Au),
            (Family::Subtitle, OutputFormat::PlainText),
            (Family::Archive, OutputFormat::Pdf)
        ]
    );
}
