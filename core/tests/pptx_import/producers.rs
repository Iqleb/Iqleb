use super::support::{
    fixture, named, objects, paragraphs, parts, plain, presentation, set, text_of, write,
};
use iqleb_core::rich_content::{
    read_pptx, CanvasSize, ObjectContent, PathCommand, PathPoint, PresetGeometry, ShapeFill,
    ShapeGeometry, ShapePath, TextDirection, UnsupportedKind,
};

#[test]
fn keynote_shaped_deck_reads_custom_geometry_as_a_path_and_reads_its_gradient() {
    let deck = presentation("keynote-shaped");
    assert_eq!(
        deck.slide_size,
        Some(CanvasSize {
            width_emu: 13_004_800,
            height_emu: 7_315_200
        })
    );
    match &named(&deck, 0, "Shape 3").content {
        ObjectContent::Shape(shape) => {
            assert_eq!(
                shape.geometry,
                ShapeGeometry::Path(ShapePath {
                    width: 100,
                    height: 100,
                    commands: vec![
                        PathCommand::Move(PathPoint { x: 0, y: 0 }),
                        PathCommand::Line(PathPoint { x: 100, y: 100 }),
                        PathCommand::Close,
                    ],
                })
            );
            assert!(
                matches!(shape.fill, ShapeFill::Gradient(_)),
                "{:?}",
                shape.fill
            );
        }
        other => panic!("{other:?}"),
    }
    match &named(&deck, 0, "Image 4").content {
        ObjectContent::Picture(image) => {
            assert_eq!(deck.media[&image.media].media_type, "image/jpeg")
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(
        paragraphs(named(&deck, 0, "Body"))[0].paragraph.runs[0]
            .style
            .font_family
            .as_deref(),
        Some("Helvetica Neue")
    );
    match &objects(&deck, 1)[0].content {
        ObjectContent::Unsupported(object) => assert_eq!(object.kind, UnsupportedKind::Media),
        other => panic!("{other:?}"),
    }
}

#[test]
fn google_slides_shaped_deck_reports_metafiles_and_presets_outside_the_subset() {
    let deck = presentation("google-slides-shaped");
    match &named(&deck, 0, "Google Shape;56;p13").content {
        ObjectContent::Unsupported(object) => {
            assert_eq!(object.kind, UnsupportedKind::Metafile);
            assert_eq!(object.detail.as_deref(), Some("emf"));
        }
        other => panic!("{other:?}"),
    }
    let geometry = |name| match &named(&deck, 1, name).content {
        ObjectContent::Shape(shape) => shape.geometry.clone(),
        other => panic!("{other:?}"),
    };
    assert_eq!(
        geometry("Google Shape;57;p13"),
        ShapeGeometry::Preset(PresetGeometry::RightArrow)
    );
    assert_eq!(
        geometry("Google Shape;58;p13"),
        ShapeGeometry::Unsupported("wave".into())
    );
    assert!(deck
        .diagnostics
        .iter()
        .any(|diagnostic| diagnostic.construct == "preset geometry"
            && diagnostic.location.slide == Some(2)));
}

#[test]
fn libreoffice_export_reads_text_notes_and_right_to_left_paragraphs() {
    let deck = read_pptx(&fixture("libreoffice-export.pptx"))
        .expect("read LibreOffice export")
        .presentation;
    assert_eq!(deck.slides.len(), 2);
    assert_eq!(deck.slides[0].notes.len(), 1);
    assert_eq!(
        plain(&deck.slides[0].notes[0]),
        "Speaker note for slide one"
    );
    let texts = objects(&deck, 0)
        .iter()
        .filter_map(|object| match &object.content {
            ObjectContent::Shape(shape) => shape.text.as_ref(),
            _ => None,
        })
        .flat_map(|body| body.paragraphs.iter().map(plain))
        .collect::<Vec<_>>();
    assert_eq!(
        texts,
        ["LibreOffice export", "First point", "Second point", "Box"]
    );
    let bidi = paragraphs(objects(&deck, 1)[0]);
    assert_eq!(
        bidi.iter().map(plain).collect::<Vec<_>>(),
        ["مرحبا بالعالم 2026", "שלום עולם 42"]
    );
    assert!(bidi
        .iter()
        .all(|paragraph| paragraph.paragraph.style.direction == TextDirection::RightToLeft));
    assert!(deck.slides[1].has_transition);
}

#[test]
fn slide_show_and_template_variants_read_through_the_same_code() {
    let directory = tempfile::tempdir().expect("tempdir");
    for (kind, file) in [("template", "deck.potx"), ("slideshow", "deck.ppsx")] {
        let mut deck = parts("powerpoint-shaped");
        let types = text_of(&deck, "[Content_Types].xml").replace(
            "presentationml.presentation.main",
            &format!("presentationml.{kind}.main"),
        );
        set(&mut deck, "[Content_Types].xml", types);
        let path = write(directory.path(), file, &deck);
        let presentation = read_pptx(&path).expect("variant reads").presentation;
        assert_eq!(presentation.slides.len(), 4, "{file}");
    }
}
