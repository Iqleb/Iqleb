use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Output;
use std::time::{SystemTime, UNIX_EPOCH};

use super::cli::Options;
use super::seeds::{
    committed_corpus, conformance_seeds, default_artifacts, default_cache, stage_corpus,
    SEED_SIZE_CAP,
};
use super::summary::{
    civil_date, classify, crash_report, line, markdown, parse_stats, total_crashes, TargetResult,
};
use super::tools::{
    build_errors, cargo_program, fuzz_command, linker_hint, missing_runtime_message, probe,
};

const CRASH_PREFIXES: [&str; 4] = ["crash-", "oom-", "timeout-", "leak-"];
const TMIN_SECONDS: u64 = 60;

pub(crate) fn run(options: &Options, repo_root: &Path) -> Result<(), String> {
    let program = cargo_program();
    if let Some(message) = probe(&program) {
        return Err(message);
    }
    let fuzz_dir = options
        .fuzz_dir
        .clone()
        .unwrap_or_else(|| repo_root.join("core").join("fuzz"));
    let targets = select_targets(&fuzz_dir, &options.targets)?;
    let artifacts = prepare_artifacts(options, repo_root)?;
    let manifest = conformance_manifest(options, repo_root);
    let seconds = options.budget.seconds_per_target(targets.len());
    let work = repo_root.join("target").join("fuzz-smoke");
    let mut results = Vec::new();
    for target in &targets {
        let seeds = manifest.as_ref().map_or_else(
            || Ok(Vec::new()),
            |(text, cache)| conformance_seeds(text, cache, target, SEED_SIZE_CAP),
        )?;
        let result = run_target(
            &program, options, &fuzz_dir, &artifacts, &work, target, seconds, &seeds,
        )?;
        println!("{}", line(&result));
        results.push(result);
    }
    let date = civil_date(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs()),
    );
    fs::create_dir_all(&work).map_err(|e| e.to_string())?;
    let summary = work.join(format!("{date}.md"));
    fs::write(&summary, markdown(&results, &date)).map_err(|e| e.to_string())?;
    println!("summary: {}", summary.display());
    if total_crashes(&results) > 0 {
        return Err(crash_report(&results, &artifacts.display().to_string()));
    }
    Ok(())
}

pub(crate) fn select_targets(fuzz_dir: &Path, requested: &[String]) -> Result<Vec<String>, String> {
    let listing = fuzz_dir.join("fuzz_targets");
    let mut available: Vec<String> = fs::read_dir(&listing)
        .map_err(|e| format!("read {}: {e}", listing.display()))?
        .filter_map(|entry| {
            let path = entry.ok()?.path();
            (path.extension()? == "rs").then(|| path.file_stem()?.to_str().map(str::to_owned))?
        })
        .collect();
    available.sort();
    if requested.is_empty() {
        return Ok(available);
    }
    if let Some(unknown) = requested.iter().find(|name| !available.contains(name)) {
        return Err(format!(
            "unknown fuzz target {unknown:?}; available: {}",
            available.join(", ")
        ));
    }
    Ok(requested.to_vec())
}

fn env_path(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).map(PathBuf::from)
}

fn prepare_artifacts(options: &Options, repo_root: &Path) -> Result<PathBuf, String> {
    let dir = options
        .artifacts
        .clone()
        .or_else(|| default_artifacts(env_path, super::home_dir()))
        .ok_or("could not choose a crash artifact directory; set IQLEB_FUZZ_ARTIFACTS")?;
    let repo = fs::canonicalize(repo_root).map_err(|e| e.to_string())?;
    if resolve_missing(&dir)?.starts_with(&repo) {
        return Err(format!(
            "the crash artifact directory {} is inside the repository; choose one outside it",
            dir.display()
        ));
    }
    create_private_dir(&dir)?;
    fs::canonicalize(&dir).map_err(|e| e.to_string())
}

fn resolve_missing(path: &Path) -> Result<PathBuf, String> {
    let absolute = std::path::absolute(path).map_err(|e| e.to_string())?;
    let mut existing = absolute.as_path();
    let mut missing = Vec::new();
    while !existing.exists() {
        let name = existing
            .file_name()
            .ok_or_else(|| format!("cannot resolve {}", path.display()))?;
        missing.push(name);
        existing = existing
            .parent()
            .ok_or_else(|| format!("cannot resolve {}", path.display()))?;
    }
    let mut resolved = fs::canonicalize(existing).map_err(|e| e.to_string())?;
    resolved.extend(missing.iter().rev());
    Ok(resolved)
}

fn create_private_dir(dir: &Path) -> Result<(), String> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder
        .create(dir)
        .map_err(|e| format!("create {}: {e}", dir.display()))?;
    #[cfg(unix)]
    fs::set_permissions(dir, std::os::unix::fs::PermissionsExt::from_mode(0o700))
        .map_err(|e| e.to_string())?;
    Ok(())
}

fn conformance_manifest(options: &Options, repo_root: &Path) -> Option<(String, PathBuf)> {
    if !options.conformance_seeds {
        return None;
    }
    let cache = options
        .corpus_cache
        .clone()
        .or_else(|| default_cache(env_path, super::home_dir()))?;
    if !cache.is_dir() {
        return None;
    }
    let manifest = fs::read_to_string(repo_root.join("scripts/corpus/manifest.json")).ok()?;
    Some((manifest, cache))
}

fn max_len(target: &str) -> u64 {
    match target {
        "sniff_delimiter" | "detect_format" | "csv_infer" | "json_read" | "nested_json" => 65_536,
        _ => 262_144,
    }
}

fn crash_files(dir: &Path) -> BTreeSet<String> {
    fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .filter(|name| CRASH_PREFIXES.iter().any(|p| name.starts_with(p)))
        .collect()
}

fn combined(output: &Output) -> String {
    format!(
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

#[allow(clippy::too_many_arguments)]
fn run_target(
    program: &str,
    options: &Options,
    fuzz_dir: &Path,
    artifacts: &Path,
    work: &Path,
    target: &str,
    seconds: u64,
    conformance: &[PathBuf],
) -> Result<TargetResult, String> {
    let corpus = work
        .join(format!("corpus-{}", std::process::id()))
        .join(target);
    let _ = fs::remove_dir_all(&corpus);
    let seeds = stage_corpus(&corpus, &committed_corpus(fuzz_dir, target), conformance)?;
    let target_artifacts = artifacts.join(target);
    create_private_dir(&target_artifacts)?;
    let before = crash_files(&target_artifacts);
    let prefix = format!(
        "{}{}",
        target_artifacts.display(),
        std::path::MAIN_SEPARATOR
    );

    let mut command = fuzz_command(program);
    command
        .args(["fuzz", "run", "--fuzz-dir"])
        .arg(fuzz_dir)
        .arg(target)
        .arg(&corpus)
        .arg("--")
        .arg(format!("-max_total_time={seconds}"))
        .arg(format!("-rss_limit_mb={}", options.rss_mb))
        .arg(format!("-malloc_limit_mb={}", options.rss_mb))
        .arg(format!("-timeout={}", options.timeout_secs))
        .arg(format!("-max_len={}", max_len(target)))
        .arg("-print_final_stats=1")
        .arg(format!("-artifact_prefix={prefix}"));
    if target.starts_with("parquet_") {
        command.arg(format!(
            "-dict={}",
            fuzz_dir.join("dict").join("parquet.dict").display()
        ));
    }
    let output = command
        .output()
        .map_err(|e| format!("could not start cargo fuzz: {e}"))?;
    let _ = fs::remove_dir_all(corpus.parent().unwrap_or(&corpus));
    let text = combined(&output);
    if !output.status.success() && !text.contains("INFO: Seed:") {
        if let Some(message) = missing_runtime_message(target, &text) {
            return Err(message);
        }
        return Err(format!(
            "cargo fuzz could not build or start {target} (exit {:?}); run `cargo +nightly fuzz build \
             --fuzz-dir {}`{} to see why{}",
            output.status.code(),
            fuzz_dir.display(),
            linker_hint(cfg!(windows)),
            build_errors(&text)
        ));
    }

    let new: Vec<String> = crash_files(&target_artifacts)
        .difference(&before)
        .cloned()
        .collect();
    for name in &new {
        minimise(
            program,
            fuzz_dir,
            target,
            &target_artifacts.join(name),
            options,
            &prefix,
        );
    }
    keep_smallest_minimised(&target_artifacts);
    let crash_count = if output.status.success() {
        new.len()
    } else {
        new.len().max(1)
    };
    let class = classify(&text);
    Ok(TargetResult {
        target: target.to_string(),
        seconds,
        seeds,
        stats: parse_stats(&text),
        crashes: vec![class; crash_count],
        unsaved: crash_count - new.len(),
    })
}

fn minimise(
    program: &str,
    fuzz_dir: &Path,
    target: &str,
    artifact: &Path,
    options: &Options,
    prefix: &str,
) {
    let _ = fuzz_command(program)
        .args(["fuzz", "tmin", "--fuzz-dir"])
        .arg(fuzz_dir)
        .arg(target)
        .arg(artifact)
        .arg("--")
        .arg(format!("-max_total_time={TMIN_SECONDS}"))
        .arg(format!("-rss_limit_mb={}", options.rss_mb))
        .arg(format!("-timeout={}", options.timeout_secs))
        .arg(format!("-artifact_prefix={prefix}"))
        .output();
}

fn keep_smallest_minimised(dir: &Path) {
    let mut found: Vec<(u64, PathBuf)> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            let entry = entry.ok()?;
            entry
                .file_name()
                .to_str()?
                .starts_with("minimized-from-")
                .then(|| Some((entry.metadata().ok()?.len(), entry.path())))?
        })
        .collect();
    found.sort();
    for (_, path) in found.into_iter().skip(1) {
        let _ = fs::remove_file(path);
    }
}
