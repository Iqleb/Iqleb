use crate::orc_hardening_support::{
    convert_fixture, convert_to_text, inspect_fixture, read_fixture,
};
use crate::orc_support_files::{copy_to, fixture_path};
use iqleb_core::OutputFormat;

const ZONES: [(&str, &str); 3] = [
    ("america_los_angeles", "America/Los_Angeles"),
    ("europe_berlin", "Europe/Berlin"),
    ("australia_sydney", "Australia/Sydney"),
];

fn iqleb_rendering(expected: &str) -> String {
    let Some((whole, nanos)) = expected.split_once('.') else {
        return expected.to_string();
    };
    let micros = &nanos[..6];
    let fraction = if micros.ends_with("000") {
        &micros[..3]
    } else {
        micros
    };
    if micros == "000000" {
        whole.to_string()
    } else {
        format!("{whole}.{fraction}")
    }
}

fn expected_column(name: &str) -> (String, Vec<String>) {
    let text = read_fixture("zones", &format!("{name}.expected"));
    let mut lines = text.lines();
    let zone = lines.next().unwrap().to_string();
    (zone, lines.map(iqleb_rendering).collect())
}

fn column_of(csv: &str) -> Vec<String> {
    csv.lines().skip(1).map(str::to_string).collect()
}

#[test]
fn wall_clocks_in_the_year_2100_and_after_follow_the_yearly_rule_of_a_dst_zone() {
    for (name, zone) in ZONES {
        let (written_zone, expected) = expected_column(name);
        assert_eq!(written_zone, zone);
        let csv = convert_fixture("zones", &format!("{name}.orc"), OutputFormat::Csv).unwrap();
        let got = column_of(&csv);
        assert_eq!(got.len(), expected.len(), "{zone}");
        assert_eq!(got, expected, "{zone}");
    }
}

#[test]
fn the_july_wall_clocks_of_2100_and_2200_follow_the_zone_that_observes_dst() {
    for (name, _) in ZONES {
        let csv = convert_fixture("zones", &format!("dst_{name}.orc"), OutputFormat::Csv).unwrap();
        assert_eq!(
            csv,
            read_fixture("zones", &format!("dst_{name}.txt")),
            "{name}"
        );
    }
    let los_angeles =
        convert_fixture("zones", "dst_america_los_angeles.orc", OutputFormat::Csv).unwrap();
    assert!(
        los_angeles.contains("\n2100-07-01T05:00:00\n"),
        "{los_angeles}"
    );
    assert!(
        los_angeles.contains("\n2200-07-01T05:00:00\n"),
        "{los_angeles}"
    );
    let berlin = convert_fixture("zones", "dst_europe_berlin.orc", OutputFormat::Csv).unwrap();
    assert!(berlin.contains("\n2100-07-01T14:00:00\n"), "{berlin}");
    assert!(berlin.contains("\n2200-07-01T14:00:00\n"), "{berlin}");
    let sydney = convert_fixture("zones", "dst_australia_sydney.orc", OutputFormat::Csv).unwrap();
    assert!(sydney.contains("\n2100-01-01T23:00:00\n"), "{sydney}");
    assert!(sydney.contains("\n2200-07-01T22:00:00\n"), "{sydney}");
}

#[test]
fn java_written_wall_clocks_read_back_as_written() {
    for name in [
        "java_walls_asia_kolkata",
        "java_walls_america_los_angeles",
        "java_dst_america_los_angeles",
        "java_dst_europe_berlin",
        "java_dst_australia_sydney",
    ] {
        let csv = convert_fixture("java", &format!("{name}.orc"), OutputFormat::Csv).unwrap();
        assert_eq!(csv, read_fixture("java", &format!("{name}.txt")), "{name}");
    }
}

#[test]
fn inspect_reports_the_java_wall_clocks_unshifted() {
    for name in ["java_walls_asia_kolkata", "java_walls_america_los_angeles"] {
        let info = inspect_fixture("java", &format!("{name}.orc")).unwrap();
        assert_eq!(info.row_count, Some(5), "{name}");
        let stats = &info.columns[0].stats;
        assert_eq!(stats.min.as_deref(), Some("1850-06-15T12:30:45"), "{name}");
        assert_eq!(stats.max.as_deref(), Some("1907-01-01T00:00:00"), "{name}");
        assert_eq!(
            info.sample[0][0].as_deref(),
            Some("1900-01-01T00:00:00"),
            "{name}"
        );
        assert_eq!(
            info.sample[1][0].as_deref(),
            Some("1883-11-17T12:00:00"),
            "{name}"
        );
    }
}

#[test]
fn the_spark_2_4_sample_reads_the_wall_clock_spark_wrote_in_the_year_1001() {
    let dir = tempfile::tempdir().unwrap();
    let orc = copy_to(
        dir.path(),
        &fixture_path("orc-writer-zone", "before_1582_ts_v2_4.snappy.orc"),
    );
    let csv = convert_to_text(&orc, OutputFormat::Csv).unwrap();
    assert_eq!(csv, "ts\n1001-01-07T01:02:03.123456\n");
}
