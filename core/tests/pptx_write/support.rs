use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use iqleb_core::rich_content::{
    read_pptx, write_pptx, CanvasRect, ObjectContent, ObjectDetail, ObjectFrame, Presentation,
    PresetGeometry, ShapeContent, ShapeFill, ShapeGeometry, Slide, SlideElement, SlideObject,
    TextBody,
};
use tempfile::TempDir;

pub(super) fn corpus() -> Vec<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures");
    let mut decks = Vec::new();
    for directory in [root.join("pptx"), root.join("deck-render").join("decks")] {
        for entry in fs::read_dir(directory).expect("fixture directory") {
            let path = entry.expect("fixture entry").path();
            if matches!(
                path.extension().and_then(|extension| extension.to_str()),
                Some("pptx" | "ppsx")
            ) {
                decks.push(path);
            }
        }
    }
    decks.sort();
    decks
}

pub(super) fn read(path: &Path) -> Presentation {
    read_pptx(path).expect("read deck").presentation
}

pub(super) fn written(presentation: &Presentation) -> (TempDir, PathBuf, Vec<u8>) {
    let directory = tempfile::tempdir().expect("tempdir");
    let path = directory.path().join("written.pptx");
    write_pptx(presentation, &path).expect("write deck");
    let bytes = fs::read(&path).expect("read written deck");
    (directory, path, bytes)
}

pub(super) fn parts(bytes: &[u8]) -> Vec<(String, Vec<u8>)> {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).expect("zip");
    (0..archive.len())
        .map(|index| {
            let mut entry = archive.by_index(index).expect("entry");
            let mut content = Vec::new();
            entry.read_to_end(&mut content).expect("read entry");
            (entry.name().expect("entry name").to_string(), content)
        })
        .collect()
}

pub(super) fn slide_xml(presentation: &Presentation) -> String {
    let (_directory, _path, bytes) = written(presentation);
    part_text(&parts(&bytes), "ppt/slides/slide1.xml")
}

pub(super) fn part_text(parts: &[(String, Vec<u8>)], name: &str) -> String {
    let (_, bytes) = parts
        .iter()
        .find(|(part, _)| part == name)
        .unwrap_or_else(|| panic!("no part {name}"));
    String::from_utf8(bytes.clone()).expect("utf-8")
}

pub(super) fn shape_deck(
    geometry: ShapeGeometry,
    fill: ShapeFill,
    text: Option<TextBody>,
) -> Presentation {
    let object = SlideObject {
        id: Some(2),
        name: Some("Shape".to_owned()),
        frame: ObjectFrame {
            bounds: Some(CanvasRect {
                x_emu: 0,
                y_emu: 0,
                width_emu: 1_000_000,
                height_emu: 500_000,
            }),
            ..ObjectFrame::default()
        },
        content: ObjectContent::Shape(ShapeContent {
            geometry,
            fill,
            stroke: None,
            text,
            placeholder: None,
        }),
        detail: ObjectDetail::default(),
    };
    Presentation {
        slides: vec![Slide {
            elements: vec![SlideElement::Object(Box::new(object))],
            ..Slide::default()
        }],
        ..Presentation::default()
    }
}

pub(super) fn only_shape(presentation: &Presentation) -> &ShapeContent {
    let SlideElement::Object(object) = &presentation.slides[0].elements[0] else {
        panic!("expected an object")
    };
    match &object.content {
        ObjectContent::Shape(shape) => shape,
        other => panic!("not a shape: {other:?}"),
    }
}

fn without_unwritable(objects: &mut Vec<SlideObject>) {
    objects.retain(|object| !matches!(object.content, ObjectContent::Unsupported(_)));
    for object in objects {
        match &mut object.content {
            ObjectContent::Group(children) => without_unwritable(children),
            ObjectContent::Shape(shape) => {
                if matches!(shape.fill, ShapeFill::Unsupported(_)) {
                    shape.fill = ShapeFill::None;
                }
                if matches!(shape.geometry, ShapeGeometry::Unsupported(_)) {
                    shape.geometry = ShapeGeometry::Preset(PresetGeometry::Rectangle);
                }
            }
            _ => {}
        }
    }
}

pub(super) fn edit_objects(slide: &mut Slide, change: impl FnOnce(&mut Vec<SlideObject>)) {
    let mut objects: Vec<SlideObject> = slide
        .elements
        .drain(..)
        .filter_map(|element| match element {
            SlideElement::Object(object) => Some(*object),
            _ => None,
        })
        .collect();
    change(&mut objects);
    slide.elements = objects
        .into_iter()
        .map(|object| SlideElement::Object(Box::new(object)))
        .collect();
}

pub(super) fn assert_slides_round_trip(model: &Presentation, deck: &Path) -> Presentation {
    let (_directory, path, _) = written(model);
    let reread = modelled(&read(&path));
    for (index, (left, right)) in model.slides.iter().zip(&reread.slides).enumerate() {
        assert_eq!(left, right, "{deck:?} slide {}", index + 1);
    }
    reread
}

pub(super) fn modelled(presentation: &Presentation) -> Presentation {
    let mut presentation = presentation.clone();
    presentation.diagnostics.clear();
    for slide in &mut presentation.slides {
        slide.notes.clear();
        slide.has_animation = false;
        slide.has_transition = false;
        edit_objects(slide, without_unwritable);
    }
    presentation
}
