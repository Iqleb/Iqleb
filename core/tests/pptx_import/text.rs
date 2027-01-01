use super::support::{named, paragraphs, plain, presentation};
use iqleb_core::rich_content::{
    AutoFit, Bullet, ListItem, ObjectContent, ParagraphAlignment, TextDirection,
};

#[test]
fn runs_inherit_size_and_font_from_master_text_styles_and_the_theme() {
    let deck = presentation("powerpoint-shaped");
    let title = &paragraphs(named(&deck, 0, "Title 1"))[0];
    let style = &title.paragraph.runs[0].style;
    assert_eq!(style.font_family.as_deref(), Some("Calibri Light"));
    assert_eq!(style.font_size_half_points, Some(88));
    let body = &paragraphs(named(&deck, 1, "Content Placeholder 2"))[0];
    assert_eq!(
        body.paragraph.runs[0].style.font_family.as_deref(),
        Some("Calibri")
    );
    assert_eq!(body.paragraph.runs[0].style.font_size_half_points, Some(56));
    assert_eq!(body.run_details[0].language.as_deref(), Some("en-US"));
}

#[test]
fn bullets_numbering_and_indentation_come_from_levels() {
    let deck = presentation("powerpoint-shaped");
    let body = paragraphs(named(&deck, 1, "Content Placeholder 2"));
    assert_eq!(
        body.iter().map(plain).collect::<Vec<_>>(),
        [
            "Revenue grew",
            "Costs held",
            "First step",
            "Second step",
            "Visit the site"
        ]
    );
    assert_eq!(body[0].bullet, Bullet::Character("\u{2022}".into()));
    assert_eq!(body[0].margin_left_emu, Some(228_600));
    assert_eq!(body[0].indent_emu, Some(-228_600));
    assert_eq!(body[1].level, 1);
    assert_eq!(body[1].bullet, Bullet::Character("\u{2013}".into()));
    assert_eq!(body[1].margin_left_emu, Some(685_800));
    assert_eq!(
        body[2..4]
            .iter()
            .map(|paragraph| paragraph.paragraph.list.clone())
            .collect::<Vec<_>>(),
        [
            Some(ListItem {
                level: 0,
                number: Some(1),
                marker: "1.".into()
            }),
            Some(ListItem {
                level: 0,
                number: Some(2),
                marker: "2.".into()
            }),
        ]
    );
    let link = body[4].paragraph.runs[1].link.as_ref().expect("hyperlink");
    assert_eq!(link.target, "https://example.com/report");
    match &named(&deck, 1, "Content Placeholder 2").content {
        ObjectContent::Shape(shape) => assert_eq!(
            shape.text.as_ref().expect("body").autofit,
            AutoFit::ShrinkText {
                font_scale_thousandths: Some(92_500),
                line_spacing_reduction_thousandths: Some(10_000)
            }
        ),
        other => panic!("{other:?}"),
    }
}

#[test]
fn arabic_and_hebrew_keep_logical_order_direction_and_language() {
    let deck = presentation("arabic-hebrew-slideshow");
    let body = paragraphs(named(&deck, 0, "مربع نص 1"));
    assert_eq!(
        body.iter().map(plain).collect::<Vec<_>>(),
        [
            "مرحبا بالعالم 2026 Iqleb",
            "שלום עולם 42",
            "Mixed English line"
        ]
    );
    assert_eq!(
        body.iter()
            .map(|paragraph| paragraph.paragraph.style.direction)
            .collect::<Vec<_>>(),
        [
            TextDirection::RightToLeft,
            TextDirection::RightToLeft,
            TextDirection::LeftToRight
        ]
    );
    assert!(body
        .iter()
        .all(|paragraph| paragraph.paragraph.style.alignment == ParagraphAlignment::Start));
    assert_eq!(
        body[0]
            .run_details
            .iter()
            .map(|detail| detail.language.as_deref())
            .collect::<Vec<_>>(),
        [Some("ar-SA"), Some("ar-SA"), Some("en-US")]
    );
    assert_eq!(
        body[0].run_details[0].complex_script_font.as_deref(),
        Some("Arial")
    );
    assert_eq!(
        body[1].run_details[0].complex_script_font.as_deref(),
        Some("David")
    );
    assert_eq!(
        body[..2]
            .iter()
            .map(|paragraph| paragraph
                .paragraph
                .list
                .as_ref()
                .map(|item| item.marker.clone()))
            .collect::<Vec<_>>(),
        [Some("1.".to_owned()), Some("2.".to_owned())]
    );
    assert_eq!(body[2].bullet, Bullet::None);
}

#[test]
fn autofit_settings_are_recorded_as_authored() {
    let deck = presentation("google-slides-shaped");
    let fit = |name| match &named(&deck, 0, name).content {
        ObjectContent::Shape(shape) => shape.text.as_ref().expect("text").autofit,
        other => panic!("{other:?}"),
    };
    assert_eq!(fit("Google Shape;54;p13"), AutoFit::None);
    assert_eq!(fit("Google Shape;55;p13"), AutoFit::ResizeShape);
    let body = paragraphs(named(&deck, 0, "Google Shape;55;p13"));
    assert_eq!(body[0].bullet, Bullet::Character("\u{25CF}".into()));
    assert_eq!(body[0].margin_left_emu, Some(457_200));
    assert_eq!(body[0].indent_emu, Some(-342_900));
    assert_eq!(body[1].level, 1);
}
