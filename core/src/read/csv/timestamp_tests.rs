use super::strict::{carries_utc_marker, carries_zone_or_sub_micros};

#[test]
fn zone_or_sub_microsecond_timestamps_are_flagged() {
    for raw in [
        "2024-01-01T10:00:00+05:00",
        "2024-01-01T10:00:00-0330",
        "2024-01-01T10:00:00+05",
        "2024-01-01 10:00:00 America/New_York",
        "2024-01-01 10:00:00 Etc/GMT+5",
        "2024-01-01 10:00:00 EST",
        "2024-01-01T00:00:00.1234567",
        "2024-01-01T00:00:00.123456789Z",
    ] {
        assert!(carries_zone_or_sub_micros(raw), "{raw}");
    }
}

#[test]
fn naive_and_utc_timestamps_are_not_flagged() {
    for raw in [
        "2024-01-01 10:00:00",
        "2024-01-01T10:00:00Z",
        "2024-01-01T10:00:00z",
        "2024-01-01T10:00:00+00:00",
        "2024-01-01T10:00:00-00:00",
        "2024-01-01T10:00:00.123456",
        "2024-01-01T10:00:00.123456+0000",
        "2024-01-01",
    ] {
        assert!(!carries_zone_or_sub_micros(raw), "{raw}");
    }
}

#[test]
fn utc_markers_are_recognised_and_naive_timestamps_are_not() {
    for raw in [
        "2024-01-01T10:00:00Z",
        "2024-01-01T10:00:00z",
        "2024-01-01 10:00:00 Z",
        "2024-01-01T10:00:00.500Z",
        "2024-01-01T10:00:00+00:00",
        "2024-01-01T10:00:00-00:00",
        "2024-01-01T10:00:00.123456+0000",
    ] {
        assert!(carries_utc_marker(raw), "{raw}");
    }
    for raw in [
        "2024-01-01 10:00:00",
        "2024-01-01T10:00",
        "2024-01-01T10:00:00.123456",
        "2024-01-01",
        "2024-01-01T10:00:00+05:00",
        "2024-01-01T10:00:00-03:30",
    ] {
        assert!(!carries_utc_marker(raw), "{raw}");
    }
}
