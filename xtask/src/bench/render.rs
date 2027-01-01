use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use serde_json::Value;

use super::schema::{check, items};
use super::stats::BYTES_PER_MIB;
use super::Stop;

fn text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null => "none".into(),
        other => other.to_string(),
    }
}

fn cell(value: &Value) -> String {
    text(value)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .replace('|', "\\|")
}

fn decimal(value: &Value) -> String {
    value
        .as_f64()
        .map_or("-".into(), |number| format!("{number:.1}"))
}

fn mebibytes(value: &Value) -> String {
    value.as_f64().map_or("-".into(), |bytes| {
        format!("{:.1} MiB", bytes / BYTES_PER_MIB)
    })
}

fn size(value: &Value) -> String {
    match value.as_u64() {
        Some(bytes) if (bytes as f64) < BYTES_PER_MIB => format!("{bytes} B"),
        _ => mebibytes(value),
    }
}

fn state(entry: &Value) -> (String, String) {
    let notes = cell(&entry["notes"]);
    match entry["status"].as_str() {
        Some("skip") => {
            let reason = notes.strip_prefix("SKIP: ").unwrap_or(&notes);
            (format!("SKIP ({reason})"), String::new())
        }
        Some("unavailable") => (format!("UNAVAILABLE ({notes})"), String::new()),
        _ => (cell(&entry["status"]), notes),
    }
}

fn sorted<'a>(document: &'a Value, key: &str, by: &[&str]) -> Vec<&'a Value> {
    let mut entries: Vec<&Value> = items(document, key).iter().collect();
    entries.sort_by_key(|entry| {
        by.iter()
            .map(|name| text(&entry[*name]))
            .collect::<Vec<_>>()
    });
    entries
}

fn table(out: &mut String, title: &str, header: &str, rows: &[Vec<String>]) {
    writeln!(out, "\n## {title}\n").expect("write to string");
    if rows.is_empty() {
        out.push_str("Not measured in this run.\n");
        return;
    }
    let columns = header.split(" | ").count();
    writeln!(out, "| {header} |\n|{}", "---|".repeat(columns)).expect("write to string");
    for row in rows {
        writeln!(out, "| {} |", row.join(" | ")).expect("write to string");
    }
}

fn ratio(entry: &Value, all: &[&Value]) -> String {
    let median = |entry: &Value| entry["summary"]["median_wall_ms"].as_f64();
    let base = all.iter().find(|other| {
        other["tool"] == "iqleb"
            && other["status"] == "ok"
            && ["id", "threads_mode"]
                .iter()
                .all(|key| other[*key] == entry[*key])
    });
    match (median(entry), base.and_then(|base| median(base))) {
        (Some(own), Some(base)) if entry["status"] == "ok" => format!("{:.2}x", own / base),
        _ => "-".into(),
    }
}

const WORKLOADS: &str = "Workload | Threads | Cache | Tool | Status | Median ms | IQR ms | p95 ms | Input MiB/s | Peak RSS | Output | Time vs Iqleb | Notes";

fn workloads(document: &Value, group: &str) -> Vec<Vec<String>> {
    let all: Vec<&Value> = sorted(
        document,
        "workloads",
        &["group", "id", "threads_mode", "tool"],
    )
    .into_iter()
    .filter(|entry| entry["group"] == group)
    .collect();
    all.iter()
        .map(|entry| {
            let (status, notes) = state(entry);
            let summary = &entry["summary"];
            vec![
                cell(&entry["id"]),
                cell(&entry["threads_mode"]),
                cell(&entry["cache_mode"]),
                cell(&entry["tool"]),
                status,
                decimal(&summary["median_wall_ms"]),
                decimal(&summary["iqr_wall_ms"]),
                decimal(&summary["p95_wall_ms"]),
                decimal(&summary["median_throughput_mib_s"]),
                mebibytes(&summary["peak_rss_max_bytes"]),
                size(&summary["output_bytes"]),
                ratio(entry, &all),
                notes,
            ]
        })
        .collect()
}

fn provenance(out: &mut String, document: &Value) {
    out.push_str("# Benchmark results\n\n## Provenance\n\n");
    writeln!(
        out,
        "- schema: {}\n- generated: {}",
        text(&document["schema_version"]),
        text(&document["generated_at_utc"])
    )
    .expect("write to string");
    for (section, keys) in [
        ("git", &["commit", "release_tag", "dirty"][..]),
        (
            "build",
            &["profile", "flags", "lto", "codegen_units", "strip", "rustc"],
        ),
        (
            "host",
            &[
                "os",
                "kernel",
                "arch",
                "cpu_model",
                "logical_cpus",
                "ram_bytes",
                "filesystem",
            ],
        ),
        ("corpus", &["tier", "manifest_sha256", "seed"]),
    ] {
        let fields: Vec<String> = keys
            .iter()
            .map(|key| format!("{key} {}", text(&document[section][*key])))
            .collect();
        writeln!(out, "- {section}: {}", fields.join("; ")).expect("write to string");
    }
}

fn tools(document: &Value) -> Vec<Vec<String>> {
    let mut ids: Vec<&String> = document["tools"]
        .as_object()
        .map(|tools| tools.keys().collect())
        .unwrap_or_default();
    ids.sort();
    ids.into_iter()
        .map(|id| {
            let tool = &document["tools"][id];
            let status = match tool["status"].as_str() {
                Some("available") => "available".into(),
                _ => format!("UNAVAILABLE ({})", cell(&tool["skip_reason"])),
            };
            vec![id.clone(), status, cell(&tool["version"])]
        })
        .collect()
}

fn commands(document: &Value) -> String {
    let mut out = String::new();
    let tier = text(&document["corpus"]["tier"]);
    let stress_only = items(document, "workloads").is_empty()
        && items(document, "cold_start").is_empty()
        && !items(document, "stress").is_empty();
    let command = if stress_only { "stress" } else { "run" };
    writeln!(
        out,
        "\nRun again with `cargo xtask bench {command} --tier {tier}`."
    )
    .expect("write to string");
    if stress_only {
        return out;
    }
    out.push_str("\nMeasured commands:\n\n```text\n");
    for key in ["workloads", "cold_start"] {
        for entry in sorted(document, key, &["group", "id", "threads_mode", "tool"]) {
            if !items(entry, "command").is_empty() {
                writeln!(out, "{}", entry["command"]).expect("write to string");
            }
        }
    }
    out.push_str("```\n");
    out
}

pub(super) fn markdown(document: &Value) -> Result<String, String> {
    check(document)?;
    let mut out = String::new();
    provenance(&mut out, document);
    table(
        &mut out,
        "Tool inventory",
        "Tool | Status | Version",
        &tools(document),
    );
    table(
        &mut out,
        "Tabular, columnar and compressed results",
        WORKLOADS,
        &workloads(document, "tabular"),
    );
    let cold: Vec<Vec<String>> = sorted(document, "cold_start", &["id", "tool"])
        .into_iter()
        .map(|entry| {
            let (status, notes) = state(entry);
            vec![
                cell(&entry["id"]),
                cell(&entry["tool"]),
                status,
                decimal(&entry["median_wall_ms"]),
                decimal(&entry["iqr_wall_ms"]),
                decimal(&entry["p95_wall_ms"]),
                notes,
            ]
        })
        .collect();
    table(
        &mut out,
        "Cold-start latency",
        "Workload | Tool | Status | Median ms | IQR ms | p95 ms | Notes",
        &cold,
    );
    let footprint: Vec<Vec<String>> = sorted(document, "footprint", &["artifact", "tool"])
        .into_iter()
        .map(|entry| {
            let (status, notes) = state(entry);
            vec![
                cell(&entry["artifact"]),
                cell(&entry["tool"]),
                status,
                size(&entry["bytes"]),
                cell(&entry["measurement_method"]),
                notes,
            ]
        })
        .collect();
    table(
        &mut out,
        "Binary and install footprint",
        "Artifact | Tool | Status | Size | Measured with | Notes",
        &footprint,
    );
    table(
        &mut out,
        "Secondary format families",
        WORKLOADS,
        &workloads(document, "secondary"),
    );
    let stress: Vec<Vec<String>> = sorted(document, "stress", &["id", "budget_mb", "tool"])
        .into_iter()
        .map(|entry| {
            let (status, notes) = state(entry);
            vec![
                cell(&entry["id"]),
                cell(&entry["tool"]),
                status,
                cell(&entry["budget_mb"]),
                cell(&entry["cgroup_limit_mb"]),
                cell(&entry["ulimit_as_mb"]),
                mebibytes(&entry["peak_rss_bytes"]),
                mebibytes(&entry["overhead_bytes"]),
                decimal(&entry["sustained_mib_s"]),
                size(&entry["peak_temp_disk_bytes"]),
                decimal(&entry["cancel_latency_ms"]),
                notes,
            ]
        })
        .collect();
    table(
        &mut out,
        "Bounded-memory stress and cooperative cancellation",
        "Scenario | Tool | Status | Budget MiB | Memory cap MiB | Address space MiB | Peak RSS | Address space above peak | Input MiB/s | Temporary disk | Cancel ms | Notes",
        &stress,
    );
    out.push_str("\n## Caveats and reproduction commands\n\n");
    for caveat in items(document, "caveats") {
        writeln!(out, "- {}", text(caveat)).expect("write to string");
    }
    out.push_str(&commands(document));
    Ok(out)
}

pub(super) fn run(args: &[String]) -> Result<(), Stop> {
    let (mut input, mut output) = (None, None);
    let mut flags = args.iter();
    while let Some(flag) = flags.next() {
        let slot = match flag.as_str() {
            "--input" => &mut input,
            "--output" => &mut output,
            other => return Err(Stop::Usage(format!("unknown flag '{other}'"))),
        };
        let value = flags
            .next()
            .ok_or_else(|| Stop::Usage(format!("{flag} needs a value")))?;
        *slot = Some(value.clone());
    }
    let input = input.ok_or_else(|| Stop::Usage("--input is required".into()))?;
    let bytes = fs::read(&input).map_err(|error| format!("reading {input}: {error}"))?;
    let document: Value =
        serde_json::from_slice(&bytes).map_err(|error| format!("{input}: {error}"))?;
    let rendered = markdown(&document).map_err(|error| format!("{input}: {error}"))?;
    match output {
        Some(path) => fs::write(Path::new(&path), rendered)
            .map_err(|error| format!("writing {path}: {error}"))?,
        None => print!("{rendered}"),
    }
    Ok(())
}
