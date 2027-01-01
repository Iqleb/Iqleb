use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Instant;

use super::map::TestMap;
use super::select::Selection;
use crate::preflight::test_lanes::{
    arrange, binaries, choose, execute, free_mib, recorded_seconds, schedule, tests_in, Binary,
    Lanes, LANES_ENV,
};
use crate::preflight::{FULL_TEST_ARGS, HEAVY_TEST_PASSES};

const NAMES_PER_CALL: usize = 24_000;

pub(super) fn build_args(selection: &Selection) -> Vec<String> {
    let mut args: Vec<String> = FULL_TEST_ARGS.iter().map(|arg| arg.to_string()).collect();
    if selection.values().any(|chosen| chosen.unit) {
        args.extend(["--lib", "--bins"].map(str::to_string));
    }
    let names: BTreeSet<&str> = selection
        .iter()
        .filter(|(_, chosen)| !chosen.unit)
        .filter_map(|(binary, _)| binary.split_once(' '))
        .map(|(_, name)| name)
        .collect();
    for name in names {
        args.extend(["--test".to_string(), name.to_string()]);
    }
    args
}

pub(super) fn calls(names: &[String]) -> Vec<Vec<String>> {
    let mut calls: Vec<Vec<String>> = Vec::new();
    let mut length = NAMES_PER_CALL;
    for name in names {
        length += name.len() + 1;
        if length > NAMES_PER_CALL {
            calls.push(Vec::new());
            length = name.len();
        }
        if let Some(call) = calls.last_mut() {
            call.push(name.clone());
        }
    }
    calls
}

pub(crate) fn run(
    root: &Path,
    map: &TestMap,
    selection: &Selection,
    threads: Option<usize>,
) -> Result<String, String> {
    if selection.is_empty() {
        return Ok("no recorded test was selected".to_string());
    }
    let start = Instant::now();
    let args = build_args(selection);
    for pass in heavy_passes(&args) {
        cargo(root, FULL_TEST_ARGS, &[&["--no-run"][..], &pass].concat())?;
    }
    let built = Command::new("cargo")
        .current_dir(root)
        .args(&args)
        .args(["--no-run", "--message-format=json-render-diagnostics"])
        .stdin(Stdio::null())
        .stderr(Stdio::inherit())
        .output()
        .map_err(|error| format!("could not run cargo: {error}"))?;
    if !built.status.success() {
        return Err(format!("cargo {} failed", args.join(" ")));
    }
    let built_in = start.elapsed().as_secs_f64();
    let programs = binaries(&String::from_utf8_lossy(&built.stdout));
    let mut missing: BTreeSet<&String> = selection.keys().collect();
    let mut chosen_tests = Vec::new();
    let (mut ran, mut listed) = (0, 0);
    for binary in programs {
        let key = binary.key();
        let Some(chosen) = selection.get(&key) else {
            continue;
        };
        missing.remove(&key);
        let recorded: BTreeSet<&str> = map
            .traces
            .iter()
            .filter(|trace| trace.binary == key)
            .map(|trace| trace.test.as_str())
            .collect();
        let present = tests_in(&binary, &["--list"])?;
        listed += present.len();
        let names: Vec<String> = present
            .into_iter()
            .filter(|test| chosen.tests.contains(test) || !recorded.contains(test.as_str()))
            .collect();
        ran += names.len();
        if !names.is_empty() {
            chosen_tests.push((binary, names));
        }
    }
    if !missing.is_empty() {
        return Err(format!("cargo built no test program for {missing:?}"));
    }
    let setting = std::env::var(LANES_ENV).ok();
    let lanes = choose(FULL_TEST_ARGS, setting.as_deref(), false, free_mib)?;
    let one_by_one = Lanes {
        pool: 1,
        rules: false,
    };
    let failed = run_tests(
        chosen_tests,
        threads,
        &lanes.unwrap_or(one_by_one),
        &mut std::io::stdout(),
    );
    if failed.is_empty() {
        Ok(format!(
            "{ran} of {listed} tests in {} programs, build {built_in:.1}s",
            selection.len()
        ))
    } else {
        Err(format!("failed: {}", failed.join(", ")))
    }
}

pub(super) fn heavy_passes(args: &[String]) -> Vec<Vec<&'static str>> {
    let is_chosen = |target: &&str| args.iter().any(|arg| arg == *target);
    HEAVY_TEST_PASSES
        .iter()
        .map(|pass| {
            let targets = pass.iter().filter(|target| is_chosen(target));
            targets.flat_map(|target| ["--test", *target]).collect()
        })
        .filter(|pass: &Vec<&str>| !pass.is_empty())
        .collect()
}

pub(super) fn cargo(root: &Path, base: &[&str], args: &[&str]) -> Result<(), String> {
    let args = [base, args].concat();
    let status = Command::new("cargo")
        .current_dir(root)
        .args(&args)
        .stdin(Stdio::null())
        .status()
        .map_err(|error| format!("could not run cargo: {error}"))?;
    status
        .success()
        .then_some(())
        .ok_or_else(|| format!("cargo {} failed", args.join(" ")))
}

pub(super) fn run_tests(
    chosen: Vec<(Binary, Vec<String>)>,
    threads: Option<usize>,
    lanes: &Lanes,
    out: &mut impl Write,
) -> Vec<String> {
    let seconds = chosen
        .first()
        .map(|(binary, _)| recorded_seconds(&binary.exe))
        .unwrap_or_default();
    let names: BTreeMap<PathBuf, Vec<String>> = chosen
        .iter()
        .map(|(binary, names)| (binary.exe.clone(), names.clone()))
        .collect();
    let programs = chosen.into_iter().map(|(binary, _)| binary).collect();
    let (serial, pool) = arrange(programs, lanes.rules, &seconds);
    let mut failed = Vec::new();
    schedule(
        serial,
        pool,
        lanes.pool,
        |binary| {
            let mut runs = calls(&names[&binary.exe])
                .into_iter()
                .map(|names| execute(binary, &names, threads, None));
            let first = runs.next().expect("a chosen program has a test");
            runs.fold(first, |mut all, run| {
                all.passed &= run.passed;
                all.output.extend(run.output);
                all
            })
        },
        |finished| {
            let _ = writeln!(out, "{}", finished.binary.running_line());
            let _ = out.write_all(&finished.output);
            if !finished.passed {
                failed.push(finished.binary.key());
            }
        },
    );
    failed.sort_unstable();
    failed
}
