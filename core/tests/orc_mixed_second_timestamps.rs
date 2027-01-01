use crate::common::inspect;
use crate::orc_support_files::{copy_to, disagreements, fixture_path, orc_to_csv};

const ISSUE_VALUES: [&str; 20] = [
    "1954-06-11T04:27:22.896626",
    "2000-12-24T04:31:11",
    "2005-10-28T07:33:29",
    "2073-06-19T12:32:27.332276",
    "2022-11-04T04:21:12.270611",
    "1996-10-30T01:43:19.403296",
    "2060-12-14T09:49:03",
    "1914-08-19T00:09:07",
    "2058-09-30T05:59:46.745912",
    "2041-04-18T00:24:52.669254",
    "1931-03-15T18:32:37",
    "1989-04-19T04:01:16.440696",
    "2098-06-13T23:21:20",
    "2109-12-22T11:28:24",
    "2072-02-10T11:35:25.341315",
    "1986-10-17T19:26:40",
    "1947-12-09T22:41:38",
    "2019-10-14T13:49:02.011674",
    "1983-01-14T18:00:18.958435",
    "1928-06-25T02:18:33",
];

fn issue_csv() -> String {
    format!("t\n{}\n", ISSUE_VALUES.join("\n"))
}

#[test]
fn mixed_timestamps_keep_their_times_in_every_compression() {
    let dir = tempfile::tempdir().unwrap();
    for (folder, name) in [
        ("orc-timestamps", "mixed_seconds_pyarrow.orc"),
        ("orc-generated", "mixed_us_uncompressed.orc"),
        ("orc-generated", "mixed_us_snappy.orc"),
        ("orc-generated", "mixed_us_zlib.orc"),
        ("orc-generated", "mixed_us_lz4.orc"),
        ("orc-generated", "mixed_us_zstd.orc"),
    ] {
        let orc = copy_to(dir.path(), &fixture_path(folder, name));
        assert_eq!(orc_to_csv(&orc), issue_csv(), "{name}");
        let info = inspect(&orc);
        let stats = &info.columns[0].stats;
        assert_eq!(stats.min.as_deref(), Some("1914-08-19T00:09:07"), "{name}");
        assert_eq!(stats.max.as_deref(), Some("2109-12-22T11:28:24"), "{name}");
        assert_eq!(info.row_count, Some(20), "{name}");
    }
}

#[test]
fn committed_pyarrow_and_pyorc_timestamp_files_match_what_pyarrow_reads() {
    let dir = fixture_path("orc-generated", "");
    let (checked, wrong) = disagreements(&dir, "ts_");
    assert!(checked >= 11, "only {checked} timestamp fixtures found");
    assert!(wrong.is_empty(), "wrong times in {wrong:?}");
}
