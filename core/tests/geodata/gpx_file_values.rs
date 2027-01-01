use super::support::gpx_lost as lost;

const WAYPOINT: &str = r#"<wpt lat="1" lon="2"><name>P</name></wpt>"#;

#[test]
fn values_of_the_file_itself_are_counted() {
    for (values, count) in [
        ("<metadata><name>Trip</name></metadata>", 1),
        (
            r#"<metadata><desc>D</desc><author><name>Ann</name><email id="a" domain="b"/></author></metadata>"#,
            4,
        ),
        (
            r#"<metadata><copyright author="Ann"><year>2026</year></copyright><link href="http://a"/></metadata>"#,
            3,
        ),
        ("<name>Trip</name><author>Ann</author>", 2),
        ("<extensions><a>1</a><b>2</b></extensions>", 2),
        ("<metadata><extensions><a>1</a></extensions></metadata>", 1),
    ] {
        let body = format!("{values}{WAYPOINT}");
        assert_eq!(lost(&body, "waypoints"), Some(count), "{values}");
    }
}

#[test]
fn bounds_and_the_time_of_the_file_give_no_loss_note() {
    let bounds = r#"<bounds minlat="1" minlon="2" maxlat="1" maxlon="2"/>"#;
    let time = "<time>2026-10-01T06:00:00Z</time>";
    for body in [
        format!("<metadata>{time}{bounds}</metadata>{WAYPOINT}"),
        format!("{time}{bounds}{WAYPOINT}"),
        format!("<metadata><name/></metadata>{WAYPOINT}<extensions/>"),
    ] {
        assert_eq!(lost(&body, "waypoints"), None, "{body}");
    }
}

#[test]
fn values_of_a_track_segment_are_counted() {
    let body = r#"<trk><trkseg><trkpt lat="1" lon="2"/><trkpt lat="3" lon="4"/><extensions><color>red</color><width>2</width></extensions></trkseg></trk>"#;
    assert_eq!(lost(body, "tracks"), Some(2));
    assert_eq!(lost(body, "track_points"), Some(2));
}
