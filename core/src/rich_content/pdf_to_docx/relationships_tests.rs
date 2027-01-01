use super::*;

#[test]
fn reflow_budget_counts_the_relationships_the_docx_writer_emits() {
    use super::super::{write_docx, CanvasSize, DocumentSection, EmbeddedMedia, Image, MediaId};

    let png = vec![
        0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44,
        0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1f,
        0x15, 0xc4, 0x89, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x44, 0x41, 0x54, 0x08, 0x1d, 0x63, 0xf8,
        0xcf, 0xc0, 0x00, 0x00, 0x03, 0x01, 0x01, 0x00, 0xc9, 0xfe, 0x92, 0xef, 0x00, 0x00, 0x00,
        0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
    ];
    let ids = ["a", "b", "c"].map(|name| MediaId(name.into()));
    let document = Document {
        media: ids
            .iter()
            .map(|id| {
                (
                    id.clone(),
                    EmbeddedMedia {
                        media_type: "image/png".into(),
                        bytes: png.clone(),
                    },
                )
            })
            .collect(),
        sections: vec![DocumentSection {
            blocks: ids
                .iter()
                .map(|id| {
                    DocumentBlock::Image(Image {
                        media: id.clone(),
                        alt_text: None,
                        description: None,
                        size: Some(CanvasSize {
                            width_emu: 914_400,
                            height_emu: 914_400,
                        }),
                        flip_horizontal: false,
                        flip_vertical: false,
                        rotation_degrees: 0,
                    })
                })
                .collect(),
            ..DocumentSection::default()
        }],
        ..Document::default()
    };

    let directory = tempfile::tempdir().expect("temporary directory");
    let path = directory.path().join("relationships.docx");
    write_docx(&document, &path).expect("write DOCX");
    let mut archive =
        zip::ZipArchive::new(std::fs::File::open(&path).expect("open DOCX")).expect("DOCX package");
    let mut xml = String::new();
    std::io::Read::read_to_string(
        &mut archive
            .by_name("word/_rels/document.xml.rels")
            .expect("document relationships part"),
        &mut xml,
    )
    .expect("read relationships part");
    assert_eq!(
        document_relationship_count(&document),
        xml.matches("<Relationship ").count()
    );
}

#[test]
fn reflow_budget_rejects_more_relationships_than_staged_validation_allows() {
    use super::super::{EmbeddedMedia, MediaId};

    let limit = usize::try_from(ProcessingLimits::default().xml.max_relationships_per_part)
        .expect("limit fits usize");
    let media = |count: usize| Document {
        media: (0..count)
            .map(|index| {
                (
                    MediaId(format!("m{index}")),
                    EmbeddedMedia {
                        media_type: "image/png".into(),
                        bytes: Vec::new(),
                    },
                )
            })
            .collect(),
        ..Document::default()
    };
    assert!(ReflowBudget::new(&media(limit - 1)).is_ok());
    let error = ReflowBudget::new(&media(limit))
        .err()
        .expect("relationship ceiling");
    assert_eq!(error.kind(), "limit-exceeded");
    assert!(error
        .to_string()
        .contains("reflowed document relationships"));
}
