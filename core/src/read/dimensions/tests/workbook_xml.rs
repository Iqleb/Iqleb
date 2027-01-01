use super::*;

#[test]
fn attr_matches_at_token_boundary_only() {
    let tag = " name=\"Sheet1\" sheetId=\"1\" r:id=\"rId7\"";
    assert_eq!(attr(tag, "r:id"), Some("rId7"));
    assert_eq!(attr(tag, "name"), Some("Sheet1"));
    assert_eq!(attr(tag, "id"), None);
}

#[test]
fn sheet_rid_and_target_resolve() {
    let workbook = r#"<workbook><sheets>
        <sheet name="Sales" sheetId="1" r:id="rId1"/>
        <sheet name="Notes" sheetId="2" r:id="rId2"/>
    </sheets></workbook>"#;
    assert_eq!(sheet_rid(workbook, "Notes").as_deref(), Some("rId2"));
    assert_eq!(sheet_rid(workbook, "Missing"), None);

    let rels = r#"<Relationships>
        <Relationship Id="rId1" Target="worksheets/sheet1.xml"/>
        <Relationship Id="rId2" Target="worksheets/sheet2.xml"/>
    </Relationships>"#;
    assert_eq!(
        relationship_targets(rels).unwrap()["rId2"],
        "worksheets/sheet2.xml"
    );
    assert_eq!(
        normalize_part("worksheets/sheet2.xml", "xl"),
        Some(Ok("xl/worksheets/sheet2.xml".to_owned()))
    );
    assert_eq!(
        normalize_part("/xl/worksheets/sheet2.xml", "xl"),
        Some(Ok("xl/worksheets/sheet2.xml".to_owned()))
    );
    assert_eq!(normalize_part("http://example.com/x.xml", "xl"), None);
}

#[test]
fn normalize_part_resolves_dot_segments_against_the_source_directory() {
    for (target, base, expected) in [
        ("./worksheets/s.xml", "xl", Ok("xl/worksheets/s.xml")),
        ("../xl/worksheets/s.xml", "xl", Ok("xl/worksheets/s.xml")),
        ("worksheets/./s.xml", "xl", Ok("xl/worksheets/s.xml")),
        (
            "worksheets/../worksheets/s.xml",
            "xl",
            Ok("xl/worksheets/s.xml"),
        ),
        (
            "/xl/../xl/worksheets/s.xml",
            "xl",
            Ok("xl/worksheets/s.xml"),
        ),
        ("../s.xml", "xl", Ok("s.xml")),
        ("./s.xml", "", Ok("s.xml")),
        ("../s.xml", "", Err(())),
        ("../../etc/x", "xl", Err(())),
        ("/../x", "xl", Err(())),
    ] {
        assert_eq!(
            normalize_part(target, base),
            Some(expected.map(str::to_owned)),
            "{target} against {base:?}"
        );
    }
}

#[test]
fn relationship_targets_take_only_an_unambiguous_id() {
    let rels = r#"<Relationships>
        <Relationship Id="rId1" Target="worksheets/sheet1.xml"/>
        <Relationship Id="rId2" Target="worksheets/sheet2.xml"/>
        <Relationship Id="rId2" Target="worksheets/other.xml"/>
        <Relationship Id="rId3"/>
        <Relationship Id="rId3" Target="worksheets/sheet3.xml"/>
        <Relationship Id="rId4" Target="worksheets/a&amp;b.xml"/>
    </Relationships>"#;
    let targets = relationship_targets(rels).unwrap();
    for (rid, expected) in [
        ("rId1", Some("worksheets/sheet1.xml")),
        ("rId2", None),
        ("rId3", Some("worksheets/sheet3.xml")),
        ("rId4", Some("worksheets/a&b.xml")),
        ("rId5", None),
    ] {
        assert_eq!(targets.get(rid).map(String::as_str), expected, "{rid}");
    }
    assert_eq!(relationship_targets("<Relationships><"), None);
}

#[test]
fn sheet_kinds_match_transitional_and_strict_relationship_types() {
    let rels = r#"<Relationships>
        <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/>
        <Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/chartsheet" Target="chartsheets/sheet1.xml"/>
        <Relationship Id="rId3" Type="http://purl.oclc.org/ooxml/officeDocument/relationships/chartsheet" Target="chartsheets/sheet2.xml"/>
        <Relationship Id="rId4" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/dialogsheet" Target="dialogsheets/sheet1.xml"/>
        <Relationship Id="rId5" Type="http://purl.oclc.org/ooxml/officeDocument/relationships/macrosheet" Target="macrosheets/sheet1.xml"/>
    </Relationships>"#;
    assert_eq!(
        sheet_kinds(rels),
        HashMap::from([
            ("rId2".to_string(), SheetKind::Chart),
            ("rId3".to_string(), SheetKind::Chart),
            ("rId4".to_string(), SheetKind::Dialog),
            ("rId5".to_string(), SheetKind::Macro),
        ])
    );
}

#[test]
fn sheet_kinds_keep_the_first_repeated_type_and_id() {
    let rel = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    let kinds = |attributes: &str| {
        sheet_kinds(&format!(
            r#"<Relationships><Relationship {attributes} Target="x.xml"/></Relationships>"#
        ))
    };
    assert_eq!(
        kinds(&format!(
            r#"Id="rId1" Type="{rel}/worksheet" Type="{rel}/chartsheet""#
        )),
        HashMap::new()
    );
    assert_eq!(
        kinds(&format!(
            r#"Id="rId1" Type="{rel}/chartsheet" Type="{rel}/worksheet""#
        )),
        HashMap::from([("rId1".to_string(), SheetKind::Chart)])
    );
    assert_eq!(
        kinds(&format!(r#"Id="rId1" Id="rId2" Type="{rel}/chartsheet""#)),
        HashMap::from([("rId1".to_string(), SheetKind::Chart)])
    );
}

#[test]
fn workbook_sheet_names_decode_entities_once_and_match_exact_attributes() {
    let xml = r#"<workbook><sheets>
        <sheet othername="wrong" name = 'R&amp;D &lt;A&gt; &quot;Q&quot; &apos;X&apos;' otherId="wrong" r:id = 'rId2'/>
        <sheet name="&#65;&#x42; &amp;amp; Ü" r:id="rId1"/>
    </sheets></workbook>"#;
    assert_eq!(
        workbook_sheets(xml).unwrap(),
        [
            ("R&D <A> \"Q\" 'X'".into(), "rId2".into(), false),
            ("AB &amp; Ü".into(), "rId1".into(), false)
        ]
    );
    assert_eq!(sheet_rid(xml, "R&D <A> \"Q\" 'X'").as_deref(), Some("rId2"));
    assert_eq!(sheet_rid(xml, "R&amp;D <A> \"Q\" 'X'"), None);
    assert_eq!(
        relationship_targets(
            r#"<Relationships><Relationship otherId="rId2" Id="rId1" Target="wrong"/><Relationship Id = 'rId2' Target = 'worksheets/a&amp;b.xml'/></Relationships>"#
        )
        .unwrap()["rId2"],
        "worksheets/a&b.xml"
    );
}

#[test]
fn workbook_sheet_names_reject_malformed_or_ambiguous_metadata() {
    for xml in [
        r#"<workbook><sheets><sheet name="Good" r:id="rId1"/></sheets>"#,
        r#"<workbook><sheets><sheet name="Good" r:id="rId1"/><sheet name="Bad&#x0;" r:id="rId2"/></sheets></workbook>"#,
        r#"<workbook><sheets><sheet name="Good" r:id="rId1"/><sheet name="Bad&unknown;" r:id="rId2"/></sheets></workbook>"#,
        r#"<workbook><sheets><sheet name="A&amp;B" r:id="rId1"/><sheet name="A&#38;B" r:id="rId2"/></sheets></workbook>"#,
        r#"<workbook><sheets><sheet name="Good" r:id="rId1"/></sheets></workbook><sheet name="Fake" r:id="rId2"/>"#,
        r#"<workbook><sheets><sheet othername="Fake" r:id="rId1"/></sheets></workbook>"#,
        r#"<workbook><sheets><sheet name="Fake" id="rId1"/></sheets></workbook>"#,
    ] {
        assert!(workbook_sheets(xml).is_err(), "accepted {xml}");
    }
}

#[test]
fn a_relationship_id_bound_to_any_prefix_resolves() {
    for xml in [
        r#"<workbook xmlns:ns1="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Report" sheetId="1" ns1:id="rId1"/></sheets></workbook>"#,
        r#"<x:workbook xmlns:x="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:rel="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><x:sheets><x:sheet name="Report" sheetId="1" rel:id="rId1"/></x:sheets></x:workbook>"#,
    ] {
        assert_eq!(
            workbook_sheets(xml).unwrap(),
            [("Report".into(), "rId1".into(), false)],
            "{xml}"
        );
    }
}

#[test]
fn distinct_sheet_names_can_reference_the_same_worksheet() {
    let xml = r#"<workbook><sheets><sheet name="First" r:id="rId1"/><sheet name="Second" r:id="rId1"/></sheets></workbook>"#;
    assert_eq!(sheet_rid(xml, "First").as_deref(), Some("rId1"));
    assert_eq!(sheet_rid(xml, "Second").as_deref(), Some("rId1"));
}
