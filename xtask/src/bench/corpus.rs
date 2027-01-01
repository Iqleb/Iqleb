use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::{json, Map, Value};

use super::Stop;
use crate::checksums::hash_file;
use crate::preflight::FULL_TEST_ARGS;

const SCHEMA_VERSION: &str = "bench-corpus-manifest.v1";
const GENERATOR_VERSION: &str = "m6-v1";
const SEED: u64 = 1_337_000_001;
pub(super) const TIERS: [&str; 3] = ["smoke", "standard", "large"];
const HELPER: &str = "iqleb_bench_corpus";
const HELPER_TEST: &str = "real_scale_corpus";
const SHARED_BUILD_ENV: &str = "IQLEB_BENCH_SHARED_BUILD";
const FIXTURES: [&str; 13] = [
    "csv_mixed",
    "csv_mixed_gz",
    "jsonl_mixed",
    "jsonl_mixed_zst",
    "json_array",
    "xlsx_shared_strings",
    "sqlite_multitable",
    "parquet_snappy",
    "parquet_zstd",
    "arrow_ipc",
    "small_csv_cold",
    "small_parquet_cold",
    "small_xlsx_cold",
];

#[cfg(test)]
mod tests;

struct Options {
    tier: String,
    corpus_dir: Option<PathBuf>,
    force: bool,
}

fn parse(args: &[String]) -> Result<Options, String> {
    let mut options = Options {
        tier: "smoke".into(),
        corpus_dir: None,
        force: false,
    };
    let mut flags = args.iter();
    while let Some(flag) = flags.next() {
        let mut value = || {
            flags
                .next()
                .cloned()
                .ok_or_else(|| format!("{flag} needs a value"))
        };
        match flag.as_str() {
            "--tier" => options.tier = value()?,
            "--corpus-dir" => options.corpus_dir = Some(PathBuf::from(value()?)),
            "--force" => options.force = true,
            other => return Err(format!("unknown flag '{other}'")),
        }
    }
    if !TIERS.contains(&options.tier.as_str()) {
        return Err(format!("unknown tier '{}'", options.tier));
    }
    Ok(options)
}

pub(super) fn target_dir(root: &Path) -> PathBuf {
    root.join(std::env::var_os("CARGO_TARGET_DIR").unwrap_or_else(|| "target".into()))
}

fn ids(fixtures: &[Value]) -> Vec<&str> {
    fixtures
        .iter()
        .map(|fixture| fixture["id"].as_str().unwrap_or_default())
        .collect()
}

pub(super) fn helper_build(shared: bool) -> Vec<&'static str> {
    if shared {
        [FULL_TEST_ARGS, &["--no-run", "--test", HELPER_TEST]].concat()
    } else {
        let build = ["build", "--release", "--locked", "-p", "iqleb-bench"];
        [&build[..], &["--bin", HELPER]].concat()
    }
}

pub(super) fn built_helper(root: &Path) -> Result<PathBuf, String> {
    let output = Command::new("cargo")
        .current_dir(root)
        .args(helper_build(std::env::var_os(SHARED_BUILD_ENV).is_some()))
        .arg("--message-format=json-render-diagnostics")
        .stdin(Stdio::null())
        .stderr(Stdio::inherit())
        .output()
        .map_err(|error| format!("could not run cargo: {error}"))?;
    if !output.status.success() {
        return Err(format!("cargo build of {HELPER} failed"));
    }
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .filter(|message| {
            message["target"]["name"] == HELPER && message["profile"]["test"] == false
        })
        .find_map(|message| message["executable"].as_str().map(PathBuf::from))
        .ok_or_else(|| format!("cargo build did not report the {HELPER} executable"))
}

fn fixture_matches(dir: &Path, fixture: &Value) -> bool {
    let Some(relative) = fixture["relative_path"].as_str() else {
        return false;
    };
    let path = dir.join(relative);
    fs::metadata(&path).is_ok_and(|metadata| Some(metadata.len()) == fixture["bytes"].as_u64())
        && hash_file(&path).is_ok_and(|digest| Some(digest.as_str()) == fixture["sha256"].as_str())
}

fn cached(dir: &Path, tier: &str) -> bool {
    let Ok(text) = fs::read(dir.join("manifest.json")) else {
        return false;
    };
    let Ok(manifest) = serde_json::from_slice::<Value>(&text) else {
        return false;
    };
    manifest["schema_version"] == SCHEMA_VERSION
        && manifest["generator_version"] == GENERATOR_VERSION
        && manifest["tier"] == tier
        && manifest["seed"] == SEED
        && manifest["fixtures"].as_array().is_some_and(|fixtures| {
            ids(fixtures) == FIXTURES
                && fixtures.iter().all(|fixture| fixture_matches(dir, fixture))
        })
}

fn manifest(dir: &Path, tier: &str, metadata: &Value) -> Result<String, String> {
    if metadata["generator_version"] != GENERATOR_VERSION
        || metadata["seed"] != SEED
        || metadata["tier"] != tier
    {
        return Err(format!(
            "{HELPER} reported generator {}, seed {} and tier {}; expected {GENERATOR_VERSION}, {SEED} and {tier}",
            metadata["generator_version"], metadata["seed"], metadata["tier"]
        ));
    }
    let entries = metadata["entries"]
        .as_array()
        .filter(|entries| ids(entries) == FIXTURES)
        .ok_or_else(|| format!("{HELPER} did not list the fixtures {FIXTURES:?}"))?;
    let mut fixtures = Vec::with_capacity(entries.len());
    for entry in entries {
        let relative = entry["relative_path"]
            .as_str()
            .ok_or_else(|| format!("{HELPER} printed an entry without relative_path: {entry}"))?;
        let path = dir.join(relative);
        let bytes = fs::metadata(&path)
            .map_err(|error| format!("reading {}: {error}", path.display()))?
            .len();
        let mut fixture = Map::new();
        for key in ["id", "family", "format", "relative_path"] {
            fixture.insert(key.into(), entry[key].clone());
        }
        fixture.insert("bytes".into(), bytes.into());
        fixture.insert("sha256".into(), hash_file(&path)?.into());
        fixture.insert("expected".into(), entry["expected"].clone());
        fixtures.push(Value::Object(fixture));
    }
    let document = json!({
        "schema_version": SCHEMA_VERSION,
        "generator_version": GENERATOR_VERSION,
        "tier": tier,
        "seed": SEED,
        "fixtures": fixtures,
    });
    serde_json::to_string_pretty(&document)
        .map(|text| text + "\n")
        .map_err(|error| error.to_string())
}

pub(super) fn ensure(
    root: &Path,
    tier: &str,
    corpus_dir: Option<PathBuf>,
    force: bool,
) -> Result<PathBuf, String> {
    let corpus =
        corpus_dir.unwrap_or_else(|| target_dir(root).join("bench-corpus").join("real-scale-v1"));
    let dir = corpus.join(tier);
    let path = dir.join("manifest.json");
    if !force && cached(&dir, tier) {
        println!("reused {}", path.display());
        return Ok(path);
    }
    let helper = built_helper(root)?;
    fs::create_dir_all(&dir).map_err(|error| format!("creating {}: {error}", dir.display()))?;
    if path.exists() {
        fs::remove_file(&path).map_err(|error| format!("removing {}: {error}", path.display()))?;
    }
    let output = Command::new(&helper)
        .args(["generate", "--tier", tier, "--force", "--output-dir"])
        .arg(&dir)
        .stdin(Stdio::null())
        .stderr(Stdio::inherit())
        .output()
        .map_err(|error| format!("running {}: {error}", helper.display()))?;
    if !output.status.success() {
        return Err(format!("{HELPER} generate failed with {}", output.status));
    }
    let metadata: Value = serde_json::from_slice(&output.stdout)
        .map_err(|error| format!("{HELPER} printed invalid JSON: {error}"))?;
    let text = manifest(&dir, tier, &metadata)?;
    let staging = dir.join(".staging-manifest.json");
    fs::write(&staging, text).map_err(|error| format!("writing {}: {error}", staging.display()))?;
    fs::rename(&staging, &path).map_err(|error| format!("writing {}: {error}", path.display()))?;
    println!("wrote {}", path.display());
    Ok(path)
}

pub(super) fn generate(args: &[String]) -> Result<(), Stop> {
    let options = parse(args).map_err(Stop::Usage)?;
    let root = crate::repo_root()?;
    ensure(&root, &options.tier, options.corpus_dir, options.force)?;
    Ok(())
}
