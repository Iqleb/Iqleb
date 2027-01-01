use serde_json::{json, Value};

use super::super::render::markdown;
use super::super::schema::check;
use super::example;

fn changed(at: &str, value: Value) -> Result<(), String> {
    let mut document = example();
    *document.pointer_mut(at).unwrap() = value;
    check(&document)
}

#[test]
fn the_example_of_the_specification_is_valid() {
    check(&example()).unwrap();
}

#[test]
fn a_document_outside_the_schema_is_refused_by_field() {
    for (at, value, named) in [
        (
            "/schema_version",
            json!("benchmark-results.v2"),
            "schema_version",
        ),
        ("/git/dirty", json!("no"), "git.dirty"),
        ("/build/profile", json!("debug"), "build.profile"),
        ("/host/ram_bytes", json!(-1), "host.ram_bytes"),
        ("/corpus/tier", json!("huge"), "corpus.tier"),
        (
            "/tools/duckdb/status",
            json!("maybe"),
            "tools.duckdb.status",
        ),
        ("/workloads/0/tool", json!("excel"), "workloads[0].tool"),
        ("/workloads/0/status", json!("fast"), "workloads[0].status"),
        (
            "/workloads/0/samples/1/wall_ms",
            json!("18"),
            "workloads[0].samples[1].wall_ms",
        ),
        (
            "/workloads/0/samples",
            json!([]),
            "workloads[0] is ok without",
        ),
        (
            "/workloads/0/summary/p95_wall_ms",
            json!(null),
            "workloads[0].summary.p95_wall_ms",
        ),
        (
            "/workloads/0/validation/passed",
            json!(false),
            "workloads[0] is ok without",
        ),
        ("/cold_start/0/samples", json!(2), "cold_start[0].samples"),
        ("/footprint/1/status", json!("ok"), "footprint[1].status"),
        ("/stress/0/exit_code", json!("130"), "stress[0].exit_code"),
        ("/caveats", json!([]), "caveats"),
    ] {
        let error = changed(at, value).unwrap_err();
        assert!(error.contains(named), "{at}: {error}");
    }
}

#[test]
fn a_missing_and_an_unknown_field_are_refused() {
    let mut document = example();
    document["tools"].as_object_mut().unwrap().remove("qsv");
    assert!(check(&document).unwrap_err().contains("tools.qsv"));
    let mut document = example();
    document["tools"]["excel"] = document["tools"]["qsv"].clone();
    assert!(check(&document).unwrap_err().contains("13 tools"));
    let mut document = example();
    document["workloads"][0]["speed"] = json!(1);
    assert!(check(&document).unwrap_err().contains("speed is not in"));
}

#[test]
fn rendering_is_the_same_whatever_the_order_of_the_input() {
    let document = example();
    let text = markdown(&document).unwrap();
    let mut shuffled = document.clone();
    shuffled["workloads"].as_array_mut().unwrap().reverse();
    let tools: Vec<_> = document["tools"]
        .as_object()
        .unwrap()
        .iter()
        .rev()
        .collect();
    shuffled["tools"] = tools
        .into_iter()
        .map(|(id, tool)| (id.clone(), tool.clone()))
        .collect::<serde_json::Map<_, _>>()
        .into();
    assert_eq!(markdown(&shuffled).unwrap(), text);
}

#[test]
fn rendering_keeps_the_sections_precision_and_skips_of_the_contract() {
    let mut document = example();
    let mut rival = document["workloads"][0].clone();
    rival["tool"] = json!("duckdb");
    rival["summary"]["median_wall_ms"] = json!(20.61);
    rival["notes"] = json!("a | b\nc");
    document["workloads"].as_array_mut().unwrap().push(rival);
    let text = markdown(&document).unwrap();
    let titles: Vec<&str> = text
        .lines()
        .filter_map(|line| line.strip_prefix("## "))
        .collect();
    assert_eq!(
        titles,
        [
            "Provenance",
            "Tool inventory",
            "Tabular, columnar and compressed results",
            "Cold-start latency",
            "Binary and install footprint",
            "Secondary format families",
            "Bounded-memory stress and cooperative cancellation",
            "Caveats and reproduction commands",
        ]
    );
    for line in [
        "| csv_to_parquet_snappy | single | warm | iqleb | ok | 18.4 | 0.4 | 18.9 | 31.7 | 14.2 MiB | 241920 B | 1.00x | wait4 ru_maxrss (Linux KiB * 1024) |",
        "| csv_to_parquet_snappy | single | warm | duckdb | ok | 20.6 | 0.4 | 18.9 | 31.7 | 14.2 MiB | 241920 B | 1.12x | a \\| b c |",
        "| xlsx_to_csv | default | warm | libreoffice | SKIP (soffice binary not found on PATH) | - | - | - | - | - | - | - |  |",
        "| OCI container image | iqleb | UNAVAILABLE (OCI packaging is not available yet) | - | docker image inspect --format '{{.Size}}' (no image yet) |  |",
        "| iqleb CLI binary (stripped release) | iqleb | available | 18.0 MiB | fs::metadata(target/release/iqleb).len() after cargo build --release --locked -p iqleb-cli | lto=true, codegen-units=1, strip=true |",
        "| polars | UNAVAILABLE (polars not importable by python3) | none |",
    ] {
        assert!(text.lines().any(|found| found == line), "{line}\n{text}");
    }
    assert!(text.contains("## Secondary format families\n\nNot measured in this run.\n"));
    assert!(text.contains("[\"target/release/iqleb\",\"--version\"]"));
}

#[test]
fn a_report_names_the_command_that_measured_it() {
    let mut document = example();
    document["cold_start"] = json!([]);
    let text = markdown(&document).unwrap();
    assert!(text.contains("`cargo xtask bench run --tier smoke`"));
    assert!(text.contains("\nMeasured commands:\n"));
    for section in ["workloads", "cold_start", "footprint"] {
        document[section] = json!([]);
    }
    let text = markdown(&document).unwrap();
    assert!(text.ends_with("`cargo xtask bench stress --tier smoke`.\n"));
}
