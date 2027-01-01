use super::support::gpx_lost as lost;

fn waypoint(values: &str) -> String {
    format!(r#"<wpt lat="1" lon="2">{values}</wpt>"#)
}

fn track(values: &str) -> String {
    format!(
        r#"<trk>{values}<trkseg><trkpt lat="1" lon="2">{values}</trkpt><trkpt lat="3" lon="4"/></trkseg></trk>"#
    )
}

fn route(values: &str) -> String {
    format!(r#"<rte>{values}<rtept lat="1" lon="2"/><rtept lat="3" lon="4"/></rte>"#)
}

#[test]
fn a_value_that_its_row_does_not_hold_is_counted() {
    for (values, count) in [
        (
            r#"<link href="http://a"><text>A</text><type>text/html</type></link>"#,
            1,
        ),
        ("<foo>1</foo>", 1),
        ("<foo><b>1</b><c>2</c></foo>", 2),
        ("<extensions><a>own<b>x</b></a></extensions>", 1),
        (r#"<extensions><c lat="5" lon="6"/></extensions>"#, 1),
        (r#"<extensions><c lon="6"/></extensions>"#, 1),
        (r#"<extensions><c unit="m">5</c></extensions>"#, 1),
        ("<name>N<b>x</b></name>", 2),
        ("<name> </name><cmt/><foo>1</foo>", 1),
        ("<extensions><a> </a><b/></extensions><foo>1</foo>", 1),
    ] {
        assert_eq!(
            lost(&waypoint(values), "waypoints"),
            Some(count),
            "{values}"
        );
        assert_eq!(
            lost(&track(values), "track_points"),
            Some(count),
            "{values}"
        );
        assert_eq!(lost(&track(values), "tracks"), Some(count), "{values}");
        assert_eq!(lost(&route(values), "routes"), Some(count), "{values}");
    }
}

#[test]
fn a_row_that_holds_every_value_gives_no_loss_note() {
    let values = r#"<name>N</name><desc/><link href="http://a"><text>A</text></link><extensions><x xmlns="urn:x"><hr xmlns:f="urn:f">9</hr></x><e:cad>80</e:cad></extensions>"#;
    assert_eq!(lost(&waypoint(values), "waypoints"), None);
    assert_eq!(lost(&track(values), "track_points"), None);
    assert_eq!(lost(&track(values), "tracks"), None);
    assert_eq!(lost(&route(values), "routes"), None);
}
