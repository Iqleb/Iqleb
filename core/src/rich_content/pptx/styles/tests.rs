use super::*;

#[test]
fn a_resolved_style_value_is_shared_by_every_use() {
    let colors = Colors {
        major_font: Some("Major".into()),
        minor_font: Some("Minor".into()),
        ..Colors::default()
    };
    for reference in ["+mj-lt", "+mn-lt"] {
        let first = colors.font(Some(reference.into())).expect("theme font");
        let second = colors.font(Some(reference.into())).expect("theme font");
        assert!(Arc::ptr_eq(&first, &second));
    }
}

const DEFAULT_STYLE: &str = r#"<defaultTextStyle><lvl1pPr algn="ctr"><defRPr lang="en-US"><latin typeface="Literal"/></defRPr><buChar char="Marker"/></lvl1pPr></defaultTextStyle>"#;

fn tree(xml: &str) -> Node {
    parse_tree(
        "part.xml",
        xml.as_bytes(),
        &mut ReadBudget::default(),
        &WorkControl::default(),
    )
    .expect("well formed")
}

fn held_text(readers: usize) -> usize {
    let source = tree(DEFAULT_STYLE);
    let held = (0..readers)
        .map(|_| list_styles(Some(&source), &Colors::default()))
        .collect::<Vec<_>>();
    held.iter()
        .flatten()
        .flat_map(|level| {
            let marker = match &level.bullet {
                Some(StyleBullet::Character(marker)) => Some(marker),
                _ => None,
            };
            [
                level.align.as_ref(),
                level.run.language.as_ref(),
                level.run.latin.as_ref(),
                marker,
            ]
        })
        .flatten()
        .map(|text| (text.as_ptr(), text.len()))
        .collect::<BTreeMap<_, _>>()
        .values()
        .sum()
}

#[test]
fn text_held_by_styles_stays_flat_from_n_to_8n() {
    let (small, large) = (held_text(4), held_text(32));
    assert!(small > 0);
    assert_eq!(small, large);
}

#[test]
fn style_tables_are_shared_by_every_copy() {
    let colors = Colors::default();
    let copy = colors.clone();
    assert!(Arc::ptr_eq(&colors.theme, &copy.theme));
    assert!(Arc::ptr_eq(
        &colors.background_styles,
        &copy.background_styles
    ));
}
