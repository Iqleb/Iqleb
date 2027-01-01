use super::support::{
    named, objects, parts, presentation, read_parts, set, shape_content, text_of, write,
};
use iqleb_core::rich_content::{
    CanvasRect, CanvasSize, ObjectContent, PresetGeometry, RgbColor, ShapeFill, ShapeGeometry,
    SlideLayoutRef, UnsupportedKind,
};

fn rgb(red: u8, green: u8, blue: u8) -> RgbColor {
    RgbColor { red, green, blue }
}

#[test]
fn slides_keep_order_size_layouts_hidden_flag_and_notes() {
    let deck = presentation("powerpoint-shaped");
    assert_eq!(
        deck.slide_size,
        Some(CanvasSize {
            width_emu: 12_192_000,
            height_emu: 6_858_000
        })
    );
    assert_eq!(deck.slides.len(), 4);
    assert_eq!(
        deck.slides
            .iter()
            .map(|slide| slide.hidden)
            .collect::<Vec<_>>(),
        [false, false, false, true]
    );
    assert_eq!(
        deck.slides
            .iter()
            .map(|slide| slide.layout)
            .collect::<Vec<_>>(),
        [
            Some(SlideLayoutRef {
                master: 0,
                layout: 0
            }),
            Some(SlideLayoutRef {
                master: 0,
                layout: 1
            }),
            Some(SlideLayoutRef {
                master: 0,
                layout: 1
            }),
            Some(SlideLayoutRef {
                master: 0,
                layout: 1
            }),
        ]
    );
    assert_eq!(deck.slides[3].notes.len(), 1);
    assert_eq!(
        deck.slides[3].notes[0].paragraph.runs[0].text,
        "Only shown on request"
    );
    assert!(deck.slides[..3].iter().all(|slide| slide.notes.is_empty()));
    assert_eq!(deck.metadata.title.as_deref(), Some("Quarterly review"));
}

#[test]
fn masters_layouts_and_theme_colours_and_fonts_are_modelled() {
    let deck = presentation("powerpoint-shaped");
    assert_eq!(deck.masters.len(), 1);
    let master = &deck.masters[0];
    assert_eq!(master.name.as_deref(), Some("Office Theme"));
    assert_eq!(master.theme, Some(0));
    assert_eq!(
        master
            .layouts
            .iter()
            .map(|layout| (layout.name.as_deref(), layout.kind.as_deref()))
            .collect::<Vec<_>>(),
        [
            (Some("Title Slide"), Some("title")),
            (Some("Title and Content"), Some("obj"))
        ]
    );
    let theme = &deck.themes[0];
    assert_eq!(theme.name.as_deref(), Some("Office Theme"));
    assert_eq!(theme.major_font.as_deref(), Some("Calibri Light"));
    assert_eq!(theme.minor_font.as_deref(), Some("Calibri"));
    assert_eq!(theme.colors["accent1"], rgb(0x44, 0x72, 0xC4));
    assert_eq!(theme.colors["dk1"], rgb(0, 0, 0));
    assert_eq!(theme.colors["lt1"], rgb(255, 255, 255));
}

#[test]
fn placeholders_inherit_their_frame_from_the_layout_then_the_master() {
    let deck = presentation("powerpoint-shaped");
    let title = named(&deck, 0, "Title 1");
    assert_eq!(
        title.frame.bounds,
        Some(CanvasRect {
            x_emu: 1_524_000,
            y_emu: 1_122_363,
            width_emu: 9_144_000,
            height_emu: 2_387_600
        })
    );
    let body = named(&deck, 1, "Content Placeholder 2");
    assert_eq!(
        body.frame.bounds,
        Some(CanvasRect {
            x_emu: 838_200,
            y_emu: 1_825_625,
            width_emu: 10_515_600,
            height_emu: 4_351_338
        })
    );
    assert_eq!(shape_content(body).placeholder.as_deref(), Some("obj"));
}

#[test]
fn z_order_follows_the_shape_tree_and_groups_map_child_coordinates() {
    let deck = presentation("powerpoint-shaped");
    assert_eq!(
        objects(&deck, 1)
            .iter()
            .map(|object| object.name.as_deref().unwrap_or_default())
            .collect::<Vec<_>>(),
        [
            "Title 1",
            "Content Placeholder 2",
            "Group 9",
            "Straight Connector 12",
            "Picture 13"
        ]
    );
    let oval = named(&deck, 1, "Oval 10");
    assert_eq!(
        oval.frame.bounds,
        Some(CanvasRect {
            x_emu: 8_000_000,
            y_emu: 4_000_000,
            width_emu: 1_000_000,
            height_emu: 1_000_000
        })
    );
    let star = named(&deck, 1, "Star 11");
    assert_eq!(
        star.frame.bounds,
        Some(CanvasRect {
            x_emu: 9_000_000,
            y_emu: 4_000_000,
            width_emu: 1_000_000,
            height_emu: 1_000_000
        })
    );
    assert_eq!(star.frame.rotation_60000ths, 5_400_000);
    assert!(star.frame.flip_horizontal);
    assert!(!star.frame.flip_vertical);
}

#[test]
fn shapes_lines_and_fills_resolve_theme_colours() {
    let deck = presentation("powerpoint-shaped");
    let shape = |name| shape_content(named(&deck, 1, name));
    let oval = shape("Oval 10");
    assert_eq!(
        oval.geometry,
        ShapeGeometry::Preset(PresetGeometry::Ellipse)
    );
    assert_eq!(oval.fill, ShapeFill::Solid(rgb(0x44, 0x72, 0xC4)));
    assert_eq!(
        oval.stroke.and_then(|stroke| stroke.color),
        Some(rgb(0x44, 0x72, 0xC4))
    );
    let star = shape("Star 11");
    assert_eq!(star.geometry, ShapeGeometry::Preset(PresetGeometry::Star5));
    assert_eq!(star.fill, ShapeFill::Solid(rgb(0xFF, 0xC0, 0x00)));
    let line = shape("Straight Connector 12");
    assert_eq!(line.geometry, ShapeGeometry::Line);
    let stroke = line.stroke.expect("line stroke");
    assert_eq!(stroke.color, Some(rgb(0xED, 0x7D, 0x31)));
    assert_eq!(stroke.width_emu, Some(19_050));
    assert!(named(&deck, 1, "Straight Connector 12").frame.flip_vertical);
}

#[test]
fn pictures_keep_their_bytes_and_tables_their_cells() {
    let deck = presentation("powerpoint-shaped");
    match &named(&deck, 1, "Picture 13").content {
        ObjectContent::Picture(image) => {
            assert_eq!(image.alt_text.as_deref(), Some("Red swatch"));
            let media = &deck.media[&image.media];
            assert_eq!(media.media_type, "image/png");
            assert!(media.bytes.starts_with(b"\x89PNG"));
        }
        other => panic!("{other:?}"),
    }
    match &named(&deck, 2, "Table 3").content {
        ObjectContent::Table(table) => {
            let cells = table
                .rows
                .iter()
                .map(|row| {
                    row.cells
                        .iter()
                        .map(|cell| cell.paragraphs[0].runs[0].text.clone())
                        .collect::<Vec<_>>()
                })
                .collect::<Vec<_>>();
            assert_eq!(cells, [["Region", "Sales"], ["North", "42"]]);
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn unsupported_objects_become_typed_placeholders_with_slide_numbers() {
    let deck = presentation("powerpoint-shaped");
    let kind = |name| match &named(&deck, 2, name).content {
        ObjectContent::Unsupported(object) => object.kind,
        other => panic!("{other:?}"),
    };
    assert_eq!(kind("Chart 4"), UnsupportedKind::Chart);
    assert_eq!(kind("Diagram 5"), UnsupportedKind::SmartArt);
    assert!(named(&deck, 2, "Chart 4").frame.bounds.is_some());
    assert!(deck.slides[2].has_animation);
    assert!(deck.slides[2].has_transition);
    let reported = deck
        .diagnostics
        .iter()
        .map(|diagnostic| (diagnostic.construct.as_str(), diagnostic.location.slide))
        .collect::<Vec<_>>();
    for expected in ["chart", "smartart", "animation", "transition"] {
        assert!(
            reported.contains(&(expected, Some(3))),
            "{expected} missing from {reported:?}"
        );
    }
}

#[test]
fn shapes_inside_alternate_content_use_the_fallback_or_the_only_choice() {
    let mut deck = parts("powerpoint-shaped");
    let shape = |id: u32, name: &str| {
        format!(
            r#"<p:sp><p:nvSpPr><p:cNvPr id="{id}" name="{name}"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="10" cy="10"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr></p:sp>"#
        )
    };
    let wrapped = format!(
        r#"<mc:AlternateContent><mc:Choice Requires="p14">{}</mc:Choice><mc:Fallback>{}</mc:Fallback></mc:AlternateContent><mc:AlternateContent><mc:Choice Requires="p14">{}</mc:Choice></mc:AlternateContent>"#,
        shape(40, "Choice with fallback"),
        shape(41, "Fallback"),
        shape(42, "Only choice")
    );
    let slide = text_of(&deck, "ppt/slides/slide1.xml").replacen(
        "</p:spTree>",
        &format!("{wrapped}</p:spTree>"),
        1,
    );
    set(&mut deck, "ppt/slides/slide1.xml", slide);
    let deck = read_parts(&deck);
    let names = objects(&deck, 0)
        .iter()
        .filter_map(|object| object.name.clone())
        .collect::<Vec<_>>();
    assert_eq!(names, ["Title 1", "Subtitle 2", "Fallback", "Only choice"]);
}

#[test]
fn model_validation_refuses_a_theme_or_layout_index_one_past_the_end() {
    use iqleb_core::rich_content::{
        ModelValidationError, Presentation, Slide, SlideLayout, SlideMaster, Theme,
    };
    let deck = |theme: usize, layout: usize| Presentation {
        masters: vec![SlideMaster {
            theme: Some(theme),
            layouts: vec![SlideLayout::default()],
            ..SlideMaster::default()
        }],
        themes: vec![Theme::default()],
        slides: vec![Slide {
            layout: Some(SlideLayoutRef { master: 0, layout }),
            ..Slide::default()
        }],
        ..Presentation::default()
    };
    assert_eq!(deck(0, 0).validate(), Ok(()));
    assert_eq!(
        deck(1, 0).validate(),
        Err(ModelValidationError::DanglingTheme { master: 0 })
    );
    assert_eq!(
        deck(0, 1).validate(),
        Err(ModelValidationError::DanglingSlideLayout { slide: 0 })
    );
}

#[test]
fn a_slide_size_must_be_positive_to_be_recorded() {
    for (cx, cy, expected) in [
        ("0", "6858000", None),
        ("12192000", "0", None),
        (
            "1",
            "1",
            Some(CanvasSize {
                width_emu: 1,
                height_emu: 1,
            }),
        ),
    ] {
        let mut deck = parts("powerpoint-shaped");
        let main = text_of(&deck, "ppt/presentation.xml").replace(
            r#"<p:sldSz cx="12192000" cy="6858000"/>"#,
            &format!(r#"<p:sldSz cx="{cx}" cy="{cy}"/>"#),
        );
        set(&mut deck, "ppt/presentation.xml", main);
        assert_eq!(read_parts(&deck).slide_size, expected, "{cx} x {cy}");
    }
}

#[test]
fn the_main_part_may_be_declared_by_a_default_content_type() {
    let mut deck = parts("powerpoint-shaped");
    let main_type =
        "application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml";
    let types = text_of(&deck, "[Content_Types].xml")
        .replace(
            &format!(r#"<Override PartName="/ppt/presentation.xml" ContentType="{main_type}"/>"#),
            "",
        )
        .replace(
            r#"<Default Extension="xml" ContentType="application/xml"/>"#,
            &format!(r#"<Default Extension="xml" ContentType="{main_type}"/>"#),
        );
    set(&mut deck, "[Content_Types].xml", types);
    assert_eq!(read_parts(&deck).slides.len(), 4);
}

#[test]
fn a_deck_reads_up_to_ten_thousand_slides_and_refuses_one_more() {
    let directory = tempfile::tempdir().expect("tempdir");
    for (count, accepted) in [(10_000, true), (10_001, false)] {
        let mut deck = parts("powerpoint-shaped");
        let ids = (0..count)
            .map(|index| format!(r#"<p:sldId id="{}" r:id="rS1"/>"#, 256 + index))
            .collect::<String>();
        let main = text_of(&deck, "ppt/presentation.xml");
        let start = main.find("<p:sldIdLst>").expect("slide list") + "<p:sldIdLst>".len();
        let end = main.find("</p:sldIdLst>").expect("slide list end");
        let main = format!("{}{ids}{}", &main[..start], &main[end..]);
        set(&mut deck, "ppt/presentation.xml", main);
        let path = write(directory.path(), &format!("slides-{count}.pptx"), &deck);
        match iqleb_core::rich_content::read_pptx(&path) {
            Ok(report) if accepted => assert_eq!(report.presentation.slides.len(), count),
            Err(error) if !accepted => assert_eq!(error.kind(), "limit-exceeded", "{error}"),
            other => panic!(
                "{count} slides: {:?}",
                other.map(|report| report.presentation.slides.len())
            ),
        }
    }
}
