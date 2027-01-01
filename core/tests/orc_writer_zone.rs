use crate::common::csv_text::csv_text as csv_of;
use crate::orc_support_files::{copy_to, fixture_path, split_tail, with_tail};
use orc_rust::proto;
use prost::Message;
use std::path::{Path, PathBuf};

const JAVA_SHORT_IDS: [(&str, &str); 25] = [
    ("ACT", "Australia/Darwin"),
    ("AET", "Australia/Sydney"),
    ("AGT", "America/Argentina/Buenos_Aires"),
    ("ART", "Africa/Cairo"),
    ("AST", "America/Anchorage"),
    ("BET", "America/Sao_Paulo"),
    ("BST", "Asia/Dhaka"),
    ("CAT", "Africa/Harare"),
    ("CNT", "America/St_Johns"),
    ("CST", "America/Chicago"),
    ("CTT", "Asia/Shanghai"),
    ("EAT", "Africa/Addis_Ababa"),
    ("ECT", "Europe/Paris"),
    ("IET", "America/Indiana/Indianapolis"),
    ("IST", "Asia/Kolkata"),
    ("JST", "Asia/Tokyo"),
    ("MIT", "Pacific/Apia"),
    ("NET", "Asia/Yerevan"),
    ("NST", "Pacific/Auckland"),
    ("PLT", "Asia/Karachi"),
    ("PNT", "America/Phoenix"),
    ("PRT", "America/Puerto_Rico"),
    ("PST", "America/Los_Angeles"),
    ("SST", "Pacific/Guadalcanal"),
    ("VST", "Asia/Ho_Chi_Minh"),
];

const ROWS_BY_ID: [&str; 25] = [
    "ACT 1950-07-01T22:04:56 1985-07-01T22:04:56 2020-01-15T22:04:56",
    "AET 1950-07-01T22:34:56 1985-07-01T22:34:56 2020-01-15T23:34:56",
    "AGT 1950-07-01T09:34:56 1985-07-01T09:34:56 2020-01-15T09:34:56",
    "ART 1950-07-01T14:34:56 1985-07-01T15:34:56 2020-01-15T14:34:56",
    "AST 1950-07-01T02:34:56 1985-07-01T04:34:56 2020-01-15T03:34:56",
    "BET 1950-07-01T09:34:56 1985-07-01T09:34:56 2020-01-15T09:34:56",
    "BST 1950-07-01T19:04:56 1985-07-01T18:34:56 2020-01-15T18:34:56",
    "CAT 1950-07-01T14:34:56 1985-07-01T14:34:56 2020-01-15T14:34:56",
    "CNT 1950-07-01T10:04:56 1985-07-01T10:04:56 2020-01-15T09:04:56",
    "CST 1950-07-01T07:34:56 1985-07-01T07:34:56 2020-01-15T06:34:56",
    "CTT 1950-07-01T20:34:56 1985-07-01T20:34:56 2020-01-15T20:34:56",
    "EAT 1950-07-01T15:34:56 1985-07-01T15:34:56 2020-01-15T15:34:56",
    "ECT 1950-07-01T13:34:56 1985-07-01T14:34:56 2020-01-15T13:34:56",
    "IET 1950-07-01T07:34:56 1985-07-01T07:34:56 2020-01-15T07:34:56",
    "IST 1950-07-01T18:04:56 1985-07-01T18:04:56 2020-01-15T18:04:56",
    "JST 1950-07-01T22:34:56 1985-07-01T21:34:56 2020-01-15T21:34:56",
    "MIT 1950-07-01T01:34:56 1985-07-01T01:34:56 2020-01-16T02:34:56",
    "NET 1950-07-01T15:34:56 1985-07-01T17:34:56 2020-01-15T16:34:56",
    "NST 1950-07-02T00:34:56 1985-07-02T00:34:56 2020-01-16T01:34:56",
    "PLT 1950-07-01T18:04:56 1985-07-01T17:34:56 2020-01-15T17:34:56",
    "PNT 1950-07-01T05:34:56 1985-07-01T05:34:56 2020-01-15T05:34:56",
    "PRT 1950-07-01T08:34:56 1985-07-01T08:34:56 2020-01-15T08:34:56",
    "PST 1950-07-01T05:34:56 1985-07-01T05:34:56 2020-01-15T04:34:56",
    "SST 1950-07-01T23:34:56 1985-07-01T23:34:56 2020-01-15T23:34:56",
    "VST 1950-07-01T20:34:56 1985-07-01T19:34:56 2020-01-15T19:34:56",
];

fn with_writer_zone(dir: &Path, name: &str, zone: &str) -> PathBuf {
    with_zone_in(dir, name, "orc-timestamps/pre1970_fraction.orc", zone)
}

fn with_zone_in(dir: &Path, name: &str, fixture: &str, zone: &str) -> PathBuf {
    let bytes = std::fs::read(fixture_path("", fixture)).expect("read ORC fixture");
    let (footer_start, postscript, mut footer) = split_tail(&bytes);
    let metadata_start = footer_start - postscript.metadata_length() as usize;
    let stripe = &mut footer.stripes[0];
    let stripe_footer_start =
        (stripe.offset() + stripe.index_length() + stripe.data_length()) as usize;
    let stripe_footer_end = stripe_footer_start + stripe.footer_length() as usize;
    let mut stripe_footer =
        proto::StripeFooter::decode(&bytes[stripe_footer_start..stripe_footer_end]).unwrap();
    stripe_footer.writer_timezone = Some(zone.to_string());
    let stripe_footer_bytes = stripe_footer.encode_to_vec();
    stripe.footer_length = Some(stripe_footer_bytes.len() as u64);
    let mut packed = bytes[..stripe_footer_start].to_vec();
    packed.extend(stripe_footer_bytes);
    packed.extend(&bytes[stripe_footer_end..metadata_start]);
    let packed = with_tail(
        packed,
        &bytes[metadata_start..footer_start],
        &footer.encode_to_vec(),
        postscript,
    );
    let path = dir.join(name);
    std::fs::write(&path, packed).expect("write ORC fixture");
    path
}

fn retimed(dir: &Path, from: &str, to: &str) -> PathBuf {
    let bytes = std::fs::read(copy_to(dir, &fixture_path("orc-writer-zone", "pst.orc"))).unwrap();
    let at = bytes
        .windows(from.len())
        .position(|w| w == from.as_bytes())
        .expect("zone name in fixture");
    let mut patched = bytes.clone();
    patched[at..at + to.len()].copy_from_slice(to.as_bytes());
    let path = dir.join("retimed.orc");
    std::fs::write(&path, patched).unwrap();
    path
}

#[test]
fn a_short_id_writer_zone_does_not_stop_a_file_without_timestamps() {
    let dir = tempfile::tempdir().unwrap();
    let pst = copy_to(dir.path(), &fixture_path("orc-writer-zone", "pst.orc"));
    assert_eq!(csv_of(&pst).unwrap(), "i,s\n1,a\n2,b\n");
    let info = iqleb_core::inspect(&pst, None).expect("inspect should succeed");
    assert_eq!(info.row_count, Some(2));
}

#[test]
fn every_java_short_id_reads_like_its_iana_zone() {
    let dir = tempfile::tempdir().unwrap();
    let utc = csv_of(&with_writer_zone(dir.path(), "utc.orc", "UTC")).unwrap();
    for (short, iana) in JAVA_SHORT_IDS {
        let named = csv_of(&with_writer_zone(dir.path(), "iana.orc", iana)).unwrap();
        let short = csv_of(&with_writer_zone(dir.path(), "short.orc", short))
            .unwrap_or_else(|e| panic!("{short}: {e}"));
        assert_eq!(short, named, "{iana}");
        if iana == "America/Los_Angeles" {
            assert_ne!(short, utc);
        }
    }
}

#[test]
fn an_unknown_writer_zone_does_not_stop_a_file_without_timestamps() {
    let dir = tempfile::tempdir().unwrap();
    let odd = retimed(dir.path(), "PST", "XYZ");
    assert_eq!(csv_of(&odd).unwrap(), "i,s\n1,a\n2,b\n");
}

#[test]
fn an_unknown_writer_zone_is_refused_by_name_when_timestamps_need_it() {
    let dir = tempfile::tempdir().unwrap();
    let odd = with_writer_zone(dir.path(), "odd.orc", "Mars/Olympus");
    for error in [
        csv_of(&odd).unwrap_err(),
        iqleb_core::inspect(&odd, None).unwrap_err(),
    ] {
        let text = error.to_string();
        assert_eq!(error.kind(), "document-refused", "{text}");
        assert!(
            text.contains("(unsupported-feature at orc-stripe-footer)"),
            "{text}"
        );
        assert!(text.contains("\"Mars/Olympus\""), "{text}");
        assert!(!text.contains("damaged"), "{text}");
    }
}

#[test]
fn every_java_short_id_places_timestamps_like_pyorc() {
    let dir = tempfile::tempdir().unwrap();
    for entry in ROWS_BY_ID {
        let (id, expected) = entry.split_once(' ').unwrap();
        let path = copy_to(
            dir.path(),
            &fixture_path("orc-writer-zone/ids", &format!("{id}.orc")),
        );
        let csv = csv_of(&path).unwrap_or_else(|e| panic!("{id}: {e}"));
        let rows: Vec<&str> = csv.lines().skip(1).collect();
        assert_eq!(rows.join(" "), expected, "{id}");
    }
}

#[test]
fn a_timestamp_with_local_time_zone_does_not_need_the_writer_zone() {
    let dir = tempfile::tempdir().unwrap();
    let instant = "orc-type-changes/utc-instant.orc";
    let utc = csv_of(&with_zone_in(dir.path(), "utc.orc", instant, "UTC")).unwrap();
    let odd = with_zone_in(dir.path(), "odd.orc", instant, "Mars/Olympus");
    assert_eq!(csv_of(&odd).unwrap(), utc);
}

#[test]
fn an_empty_writer_zone_reads_as_utc() {
    let dir = tempfile::tempdir().unwrap();
    let utc = csv_of(&with_writer_zone(dir.path(), "utc.orc", "UTC")).unwrap();
    let empty = with_writer_zone(dir.path(), "empty.orc", "");
    assert_eq!(csv_of(&empty).unwrap(), utc);
}

#[test]
fn a_long_unknown_writer_zone_is_cut_in_the_refusal() {
    let dir = tempfile::tempdir().unwrap();
    let odd = with_writer_zone(dir.path(), "odd.orc", &format!("{}\n", "z".repeat(5_000)));
    let text = csv_of(&odd).unwrap_err().to_string();
    assert!(text.len() < 600, "{}", text.len());
    assert!(
        text.contains(&format!("\"{}\u{2026}\"", "z".repeat(64))),
        "{text}"
    );
}
