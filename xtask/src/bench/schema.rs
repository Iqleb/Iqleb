use serde_json::Value;

use super::tools::IDS;

pub(super) const VERSION: &str = "benchmark-results.v1";

#[derive(Clone, Copy)]
enum Kind {
    Text,
    TextOrNull,
    Count,
    CountOrNull,
    Number,
    NumberOrNull,
    Flag,
    List,
    Object,
    ObjectOrNull,
    OneOf(&'static [&'static str]),
}
use Kind::*;

type Shape = &'static [(&'static str, Kind)];

const STATUS: Kind = OneOf(&["ok", "skip", "failed", "validation_failed"]);
const STRESS_STATUS: Kind = OneOf(&["ok", "skip", "failed", "validation_failed", "oom"]);
const PRESENCE: Kind = OneOf(&["available", "unavailable"]);

const DOCUMENT: Shape = &[
    ("schema_version", OneOf(&[VERSION])),
    ("generated_at_utc", Text),
    ("git", Object),
    ("build", Object),
    ("host", Object),
    ("corpus", Object),
    ("tools", Object),
    ("workloads", List),
    ("cold_start", List),
    ("footprint", List),
    ("stress", List),
    ("caveats", List),
];
const GIT: Shape = &[
    ("commit", Text),
    ("release_tag", TextOrNull),
    ("dirty", Flag),
];
const BUILD: Shape = &[
    ("profile", OneOf(&["release"])),
    ("flags", List),
    ("lto", Flag),
    ("codegen_units", Count),
    ("strip", Flag),
    ("rustc", Text),
];
const HOST: Shape = &[
    ("os", Text),
    ("kernel", Text),
    ("arch", Text),
    ("cpu_model", Text),
    ("logical_cpus", Count),
    ("ram_bytes", Count),
    ("filesystem", Text),
];
const CORPUS: Shape = &[
    ("tier", OneOf(&super::corpus::TIERS)),
    ("manifest_sha256", Text),
    ("seed", Count),
];
const TOOL: Shape = &[
    ("status", PRESENCE),
    ("version", TextOrNull),
    ("binary_path", TextOrNull),
    ("skip_reason", TextOrNull),
];
const WORKLOAD: Shape = &[
    ("id", Text),
    ("group", OneOf(&["tabular", "secondary"])),
    (
        "family",
        OneOf(&["tabular", "image", "document", "archive"]),
    ),
    ("fixture_id", Text),
    ("input_bytes", Count),
    ("tool", Text),
    ("threads_mode", OneOf(&["single", "default"])),
    (
        "cache_mode",
        OneOf(&[
            "warm",
            "cold_drop_caches",
            "cold_fadvise",
            "cold_uncached_copy",
        ]),
    ),
    ("status", STATUS),
    ("command", List),
    ("samples", List),
    ("summary", ObjectOrNull),
    ("validation", ObjectOrNull),
    ("notes", Text),
];
const SAMPLE: Shape = &[
    ("wall_ms", Number),
    ("throughput_mib_s", Number),
    ("peak_rss_bytes", Count),
    ("output_bytes", Count),
    ("exit_code", Number),
];
const SUMMARY: Shape = &[
    ("median_wall_ms", Number),
    ("iqr_wall_ms", Number),
    ("p95_wall_ms", Number),
    ("median_throughput_mib_s", Number),
    ("peak_rss_max_bytes", Count),
    ("peak_rss_median_bytes", Count),
    ("output_bytes", Count),
];
const VALIDATION: Shape = &[("passed", Flag), ("details", Text)];
const COLD_START: Shape = &[
    ("id", Text),
    ("tool", Text),
    ("status", STATUS),
    ("command", List),
    ("samples", List),
    ("median_wall_ms", NumberOrNull),
    ("iqr_wall_ms", NumberOrNull),
    ("p95_wall_ms", NumberOrNull),
    ("validation", ObjectOrNull),
    ("notes", Text),
];
const FOOTPRINT: Shape = &[
    ("artifact", Text),
    ("tool", Text),
    ("bytes", CountOrNull),
    ("measurement_method", Text),
    ("status", PRESENCE),
    ("notes", Text),
];
const STRESS: Shape = &[
    ("id", Text),
    ("fixture_id", Text),
    ("tool", Text),
    ("status", STRESS_STATUS),
    ("budget_mb", CountOrNull),
    ("cgroup_limit_mb", CountOrNull),
    ("ulimit_as_mb", CountOrNull),
    ("peak_rss_bytes", CountOrNull),
    ("overhead_bytes", CountOrNull),
    ("sustained_mib_s", NumberOrNull),
    ("peak_temp_disk_bytes", CountOrNull),
    ("cancel_latency_ms", NumberOrNull),
    ("exit_code", NumberOrNull),
    ("leftover_temp_files", List),
    ("validation", ObjectOrNull),
    ("notes", Text),
];

fn fits(value: &Value, kind: Kind) -> bool {
    match kind {
        Text => value.is_string(),
        TextOrNull => value.is_string() || value.is_null(),
        Count => value.is_u64(),
        CountOrNull => value.is_u64() || value.is_null(),
        Number => value.is_number(),
        NumberOrNull => value.is_number() || value.is_null(),
        Flag => value.is_boolean(),
        List => value.is_array(),
        Object => value.is_object(),
        ObjectOrNull => value.is_object() || value.is_null(),
        OneOf(names) => value.as_str().is_some_and(|text| names.contains(&text)),
    }
}

fn shaped(at: &str, value: &Value, shape: Shape) -> Result<(), String> {
    let object = value
        .as_object()
        .ok_or_else(|| format!("{at} is not an object"))?;
    for (key, kind) in shape {
        match object.get(*key) {
            None => return Err(format!("{at}.{key} is missing")),
            Some(value) if !fits(value, *kind) => {
                return Err(format!("{at}.{key} has the wrong value {value}"))
            }
            Some(_) => {}
        }
    }
    match object
        .keys()
        .find(|key| !shape.iter().any(|(name, _)| name == key))
    {
        Some(key) => Err(format!("{at}.{key} is not in {VERSION}")),
        None => Ok(()),
    }
}

pub(super) fn items<'a>(document: &'a Value, key: &str) -> &'a [Value] {
    document[key].as_array().map_or(&[], Vec::as_slice)
}

fn entries(document: &Value, key: &str, shape: Shape) -> Result<(), String> {
    for (index, entry) in items(document, key).iter().enumerate() {
        let at = format!("{key}[{index}]");
        shaped(&at, entry, shape)?;
        let tool = entry["tool"].as_str().unwrap_or_default();
        if !IDS.contains(&tool) {
            return Err(format!("{at}.tool '{tool}' is not one of the tools"));
        }
        if entry.get("validation").is_some_and(Value::is_object) {
            shaped(
                &format!("{at}.validation"),
                &entry["validation"],
                VALIDATION,
            )?;
        }
    }
    Ok(())
}

pub(super) fn check(document: &Value) -> Result<(), String> {
    shaped("document", document, DOCUMENT)?;
    for (key, shape) in [
        ("git", GIT),
        ("build", BUILD),
        ("host", HOST),
        ("corpus", CORPUS),
    ] {
        shaped(key, &document[key], shape)?;
    }
    for id in IDS {
        shaped(&format!("tools.{id}"), &document["tools"][id], TOOL)?;
    }
    if document["tools"].as_object().map(|tools| tools.len()) != Some(IDS.len()) {
        return Err(format!("tools does not hold exactly {} tools", IDS.len()));
    }
    for (key, shape) in [
        ("workloads", WORKLOAD),
        ("cold_start", COLD_START),
        ("footprint", FOOTPRINT),
        ("stress", STRESS),
    ] {
        entries(document, key, shape)?;
    }
    for (index, entry) in items(document, "workloads").iter().enumerate() {
        let at = format!("workloads[{index}]");
        for (sample, value) in items(entry, "samples").iter().enumerate() {
            shaped(&format!("{at}.samples[{sample}]"), value, SAMPLE)?;
        }
        if entry["summary"].is_object() {
            shaped(&format!("{at}.summary"), &entry["summary"], SUMMARY)?;
        }
        let measured = !items(entry, "samples").is_empty()
            && entry["summary"].is_object()
            && entry["validation"]["passed"] == true;
        if entry["status"] == "ok" && !measured {
            return Err(format!("{at} is ok without samples, summary or validation"));
        }
    }
    if items(document, "caveats").is_empty()
        || !items(document, "caveats").iter().all(Value::is_string)
    {
        return Err("caveats must hold at least one text".into());
    }
    Ok(())
}
