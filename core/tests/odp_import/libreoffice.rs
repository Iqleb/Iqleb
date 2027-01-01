use super::support::*;
use crate::common::options::options_for;
use iqleb_core::rich_content::{
    read_odp, read_pptx, Bullet, ObjectContent, Presentation, SlideElement, TextDirection,
    UnsupportedKind,
};
use std::path::{Path, PathBuf};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("odp")
        .join(name)
}

fn load(name: &str) -> Presentation {
    read_odp(&fixture(name))
        .unwrap_or_else(|error| panic!("{name}: {error}"))
        .presentation
}

fn flatten(
    object: &iqleb_core::rich_content::SlideObject,
) -> Vec<&iqleb_core::rich_content::SlideObject> {
    match &object.content {
        ObjectContent::Group(children) => children.iter().flat_map(flatten).collect(),
        _ => vec![object],
    }
}

fn all_objects(deck: &Presentation) -> Vec<&iqleb_core::rich_content::SlideObject> {
    deck.slides
        .iter()
        .flat_map(|slide| slide.elements.iter())
        .filter_map(|element| match element {
            SlideElement::Object(object) => Some(object.as_ref()),
            _ => None,
        })
        .flat_map(|object| flatten(object))
        .collect()
}

fn all_text(deck: &Presentation) -> String {
    all_objects(deck)
        .into_iter()
        .filter_map(|object| match &object.content {
            ObjectContent::Shape(shape) => shape.text.as_ref(),
            _ => None,
        })
        .flat_map(|body| body.paragraphs.iter())
        .map(text_of)
        .collect::<Vec<_>>()
        .join("\n")
}

const FIXTURES: [&str; 11] = [
    "libreoffice-bullets.odp",
    "libreoffice-group.odp",
    "libreoffice-hidden-slide.odp",
    "libreoffice-multi-slide.odp",
    "libreoffice-picture-png.odp",
    "libreoffice-presets.odp",
    "libreoffice-rtl-arabic.odp",
    "libreoffice-rtl-hebrew.odp",
    "libreoffice-table.odp",
    "libreoffice-unsupported-chart.odp",
    "libreoffice-rtl-arabic.fodp",
];

#[test]
fn every_fixture_reads_into_a_valid_model() {
    for name in FIXTURES {
        let deck = load(name);
        deck.validate()
            .unwrap_or_else(|error| panic!("{name}: {error:?}"));
        assert!(!deck.slides.is_empty(), "{name}");
        assert!(deck.slide_size.is_some(), "{name}");
    }
}

#[test]
fn arabic_text_keeps_logical_order_and_right_to_left_direction() {
    for name in ["libreoffice-rtl-arabic.odp", "libreoffice-rtl-arabic.fodp"] {
        let deck = load(name);
        let text = all_text(&deck);
        assert!(
            text.chars()
                .any(|character| ('\u{0600}'..='\u{06FF}').contains(&character)),
            "{name}: {text}"
        );
        let rtl = all_objects(&deck)
            .into_iter()
            .any(|object| match &object.content {
                ObjectContent::Shape(shape) => shape
                    .text
                    .iter()
                    .flat_map(|body| &body.paragraphs)
                    .any(|paragraph| {
                        paragraph.paragraph.style.direction == TextDirection::RightToLeft
                    }),
                _ => false,
            });
        assert!(rtl, "{name}");
    }
    assert!(all_text(&load("libreoffice-rtl-hebrew.odp"))
        .chars()
        .any(|character| ('\u{0590}'..='\u{05FF}').contains(&character)));
}

#[test]
fn flat_and_packaged_forms_agree() {
    let packaged = load("libreoffice-rtl-arabic.odp");
    let flat = load("libreoffice-rtl-arabic.fodp");
    assert_eq!(all_text(&packaged), all_text(&flat));
    assert_eq!(packaged.slides.len(), flat.slides.len());
    assert_eq!(packaged.slide_size, flat.slide_size);
}

#[test]
fn tables_pictures_bullets_and_groups_are_found() {
    let table = load("libreoffice-table.odp");
    let tables: Vec<_> = all_objects(&table)
        .into_iter()
        .filter_map(|object| match &object.content {
            ObjectContent::Table(table) => Some((table, object)),
            _ => None,
        })
        .collect();
    assert_eq!(tables.len(), 1);
    assert_eq!(tables[0].0.rows.len(), 4);
    assert_eq!(tables[0].0.rows[0].cells.len(), 3);
    assert!(tables[0].1.detail.table.is_some());
    assert!(all_text(&table).is_empty());

    let picture = load("libreoffice-picture-png.odp");
    assert!(all_objects(&picture)
        .into_iter()
        .any(|object| matches!(object.content, ObjectContent::Picture(_))));
    assert_eq!(
        picture.media.values().next().unwrap().media_type,
        "image/png"
    );

    let bullets = load("libreoffice-bullets.odp");
    let kinds: Vec<_> = all_objects(&bullets)
        .into_iter()
        .filter_map(|object| match &object.content {
            ObjectContent::Shape(shape) => shape.text.as_ref(),
            _ => None,
        })
        .flat_map(|body| body.paragraphs.iter())
        .map(|paragraph| paragraph.bullet.clone())
        .collect();
    assert!(kinds
        .iter()
        .any(|bullet| matches!(bullet, Bullet::Character(_))));

    let group = load("libreoffice-group.odp");
    assert!(group.slides[0].elements.iter().any(|element| matches!(
        element,
        SlideElement::Object(object) if matches!(object.content, ObjectContent::Group(_))
    )));
}

#[test]
fn hidden_slides_charts_and_slide_counts() {
    assert!(load("libreoffice-hidden-slide.odp")
        .slides
        .iter()
        .any(|slide| slide.hidden));
    assert!(load("libreoffice-multi-slide.odp").slides.len() > 1);
    let chart = load("libreoffice-unsupported-chart.odp");
    assert!(all_objects(&chart).into_iter().any(|object| matches!(
        &object.content,
        ObjectContent::Unsupported(unsupported) if unsupported.kind == UnsupportedKind::Chart
    )));
}

#[test]
fn presets_map_to_the_preset_subset() {
    let deck = load("libreoffice-presets.odp");
    let supported = all_objects(&deck)
        .into_iter()
        .filter(|object| matches!(&object.content, ObjectContent::Shape(shape) if matches!(shape.geometry, iqleb_core::rich_content::ShapeGeometry::Preset(_))))
        .count();
    assert!(supported >= 10, "{supported}");
}

#[test]
fn fixtures_convert_to_every_target_and_the_pptx_reopens() {
    let directory = tempfile::tempdir().unwrap();
    for name in FIXTURES {
        let input = fixture(name);
        for (target, extension) in [
            (iqleb_core::OutputFormat::Pdf, "pdf"),
            (iqleb_core::OutputFormat::Png, "png"),
            (iqleb_core::OutputFormat::Jpeg, "jpg"),
            (iqleb_core::OutputFormat::Pptx, "pptx"),
        ] {
            let output = directory.path().join(format!("{name}.{extension}"));
            let options = options_for(target);
            iqleb_core::convert(&input, &output, &options, |_| {})
                .unwrap_or_else(|error| panic!("{name} to {extension}: {error}"));
            assert!(
                std::fs::metadata(&output).unwrap().len() > 0,
                "{name} {extension}"
            );
            if extension == "pptx" {
                let reopened = read_pptx(&output).unwrap_or_else(|error| panic!("{name}: {error}"));
                assert_eq!(
                    reopened.presentation.slides.len(),
                    load(name).slides.len(),
                    "{name}"
                );
            }
        }
    }
}

#[test]
fn inspection_summarises_a_deck_without_converting_it() {
    let inspection =
        iqleb_core::rich_content::inspect_odp(&fixture("libreoffice-multi-slide.odp")).unwrap();
    assert_eq!(
        inspection.slides,
        load("libreoffice-multi-slide.odp").slides.len()
    );
}
