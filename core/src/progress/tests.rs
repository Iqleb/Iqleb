use super::{DiscoveryProgress, Progress};

#[test]
fn fraction_prefers_bytes_and_clamps_to_one() {
    let p = Progress {
        rows: 5,
        bytes_read: Some(150),
        total_bytes: 100,
        total_rows: Some(1000),
    };
    assert_eq!(p.fraction(), Some(1.0));
}

#[test]
fn fraction_falls_back_to_rows_when_bytes_are_absent() {
    let p = Progress {
        rows: 25,
        bytes_read: None,
        total_bytes: 100,
        total_rows: Some(100),
    };
    assert_eq!(p.fraction(), Some(0.25));
}

#[test]
fn fraction_is_none_without_either_measure() {
    let p = Progress {
        rows: 25,
        bytes_read: None,
        total_bytes: 100,
        total_rows: None,
    };
    assert_eq!(p.fraction(), None);
}

#[test]
fn discovery_reports_its_first_scan_at_once_and_throttles_the_rest() {
    let mut seen: Vec<Progress> = Vec::new();
    {
        let mut discovery = DiscoveryProgress::new(|p| seen.push(p), 500);
        discovery.report(120);
        discovery.report(240);
    }
    assert_eq!(
        seen.len(),
        1,
        "the second report is inside the throttle window"
    );
    assert_eq!(seen[0].rows, 0, "discovery precedes every row");
    assert_eq!(seen[0].bytes_read, Some(120));
    assert_eq!(seen[0].total_bytes, 500);
    assert_eq!(seen[0].total_rows, None);
}
