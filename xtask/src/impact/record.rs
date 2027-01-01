use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

use super::coverage::{write_wrapper, Tools, OUTPUT_ENV};
use super::map::{TestMap, Trace};
use super::sources::at_commit;
use super::strace::{inside, observed, CALLS};
use super::{Index, Key};
use crate::preflight::test_lanes::{binaries, test_command, tests_in, Binary};
use crate::preflight::FULL_TEST_ARGS;

struct Recorder<'a> {
    root: &'a Path,
    tools: Tools,
    ids: HashMap<String, Option<u32>>,
}

pub(crate) fn record(
    root: &Path,
    commit: &str,
    earlier: Option<(TestMap, super::Selection)>,
) -> Result<TestMap, String> {
    let folder = root.join("target/test-map");
    std::fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
    let tools = Tools::find(root)?;
    std::env::set_var(OUTPUT_ENV, "/dev/null");
    let output = build(root, &folder)?;
    let mut work = Vec::new();
    let programs = binaries(&output);
    for binary in programs.iter().filter(|binary| binary.package != "xtask") {
        let ignored = tests_in(binary, &["--list", "--ignored"])?;
        let tests = tests_in(binary, &["--list"])?.into_iter();
        let recorded = tests.filter(|test| !ignored.contains(test));
        work.extend(recorded.map(|test| (binary, test)));
    }
    let sources = at_commit(root, commit)?;
    let index = Index::new(&sources);
    let mut located: HashMap<String, Option<Key>> = HashMap::new();
    for exe in executables(&output) {
        for (symbol, (file, line)) in tools.functions(&exe)? {
            let Some(path) = inside(Path::new(&file), root) else {
                located.insert(symbol, None);
                continue;
            };
            let Some(key) = index.function_at(&path, line) else {
                return Err(format!("no item at {path}:{line}"));
            };
            located.insert(symbol, Some(key));
        }
    }
    let numbers = numbered(&located);
    let ids = located
        .into_iter()
        .map(|(symbol, key)| (symbol, key.map(|key| numbers[&key])))
        .collect();
    let recorder = Recorder { root, tools, ids };
    let kept = earlier.map_or_else(Vec::new, |(map, selection)| {
        unchanged(&map, &selection, &numbers, &work)
    });
    let known: BTreeSet<(&str, &str)> = kept
        .iter()
        .map(|trace| (trace.binary.as_str(), trace.test.as_str()))
        .collect();
    work.retain(|(binary, test)| !known.contains(&(binary.key().as_str(), test.as_str())));
    println!("test map: {} tests kept, {} to run", kept.len(), work.len());
    let mut traces = recorder.run(&folder, &work)?;
    traces.extend(kept.iter().cloned());
    traces.sort_by(|a, b| (&a.binary, &a.test).cmp(&(&b.binary, &b.test)));
    Ok(TestMap {
        commit: commit.to_string(),
        functions: numbers.into_keys().collect(),
        traces,
    })
}

pub(crate) fn numbered(located: &HashMap<String, Option<Key>>) -> BTreeMap<Key, u32> {
    let sorted: BTreeSet<&Key> = located.values().flatten().collect();
    sorted.into_iter().cloned().zip(0..).collect()
}

fn executables(output: &str) -> BTreeSet<PathBuf> {
    output
        .lines()
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .filter_map(|message| message["executable"].as_str().map(PathBuf::from))
        .collect()
}

fn build(root: &Path, folder: &Path) -> Result<String, String> {
    let output = Command::new("cargo")
        .current_dir(root)
        .args(FULL_TEST_ARGS)
        .args(["--no-run", "--message-format=json-render-diagnostics"])
        .env("RUSTC_WORKSPACE_WRAPPER", write_wrapper(folder)?)
        .env("CARGO_TARGET_DIR", folder)
        .env("CARGO_INCREMENTAL", "0")
        .stdin(Stdio::null())
        .stderr(Stdio::inherit())
        .output()
        .map_err(|error| format!("could not run cargo: {error}"))?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        Err("the instrumented build failed".to_string())
    }
}

fn unchanged(
    map: &TestMap,
    selection: &super::Selection,
    numbers: &BTreeMap<Key, u32>,
    work: &[(&Binary, String)],
) -> Vec<Trace> {
    let present: BTreeSet<(String, &str)> = work
        .iter()
        .map(|(binary, test)| (binary.key(), test.as_str()))
        .collect();
    let kept = map.traces.iter().filter(|trace| {
        let chosen = selection.get(&trace.binary);
        present.contains(&(trace.binary.clone(), trace.test.as_str()))
            && !chosen.is_some_and(|chosen| chosen.tests.contains(&trace.test))
    });
    kept.filter_map(|trace| {
        let keys = trace
            .functions
            .iter()
            .map(|id| &map.functions[*id as usize]);
        let functions = keys
            .map(|key| numbers.get(key).copied())
            .collect::<Option<_>>()?;
        Some(Trace {
            functions,
            ..trace.clone()
        })
    })
    .collect()
}

impl Recorder<'_> {
    fn run(&self, folder: &Path, work: &[(&Binary, String)]) -> Result<Vec<Trace>, String> {
        let next = AtomicUsize::new(0);
        let traces = Mutex::new(Vec::new());
        let lanes = std::thread::available_parallelism().map_or(1, usize::from);
        std::thread::scope(|scope| {
            let workers: Vec<_> = (0..lanes)
                .map(|lane| {
                    let (next, traces) = (&next, &traces);
                    let scratch = folder.join(format!("lane{lane}"));
                    scope.spawn(move || -> Result<(), String> {
                        while let Some((binary, test)) =
                            work.get(next.fetch_add(1, Ordering::Relaxed))
                        {
                            let trace = self.trace(binary, test, &scratch)?;
                            traces
                                .lock()
                                .map_err(|error| error.to_string())?
                                .push(trace);
                        }
                        Ok(())
                    })
                })
                .collect();
            workers
                .into_iter()
                .try_for_each(|worker| worker.join().map_err(|_| "a lane stopped".to_string())?)
        })?;
        traces.into_inner().map_err(|error| error.to_string())
    }

    fn trace(&self, binary: &Binary, test: &str, scratch: &PathBuf) -> Result<Trace, String> {
        let _ = std::fs::remove_dir_all(scratch);
        std::fs::create_dir_all(scratch).map_err(|error| error.to_string())?;
        let log = scratch.join("calls");
        let mut strace = Command::new("strace");
        strace.args([
            "-f",
            "-qq",
            "--seccomp-bpf",
            "-e",
            CALLS,
            "-e",
            "signal=none",
        ]);
        strace.args(["-s", "4096", "-o"]).arg(&log).arg(&binary.exe);
        strace.args(["--exact", test, "--test-threads", "1"]);
        let passed = test_command(strace, binary)
            .env(OUTPUT_ENV, scratch.join("%p-%m.profraw"))
            .output()
            .map_err(|error| format!("could not run strace: {error}"))?
            .status
            .success();
        let calls = std::fs::read(&log).map_err(|error| error.to_string())?;
        let folder = binary.manifest.parent().unwrap_or(self.root);
        let seen = observed(&String::from_utf8_lossy(&calls), self.root, folder);
        let mut functions = BTreeSet::new();
        let mut profiles = 0;
        let mut all_known = true;
        for entry in std::fs::read_dir(scratch).map_err(|error| error.to_string())? {
            let path = entry.map_err(|error| error.to_string())?.path();
            if path.extension().is_some_and(|kind| kind == "profraw") {
                let Ok(names) = self.tools.executed(&path) else {
                    continue;
                };
                profiles += 1;
                for name in &names {
                    match self.ids.get(name) {
                        Some(id) => functions.extend(*id),
                        None => all_known = false,
                    }
                }
            }
        }
        let complete = passed && all_known && !seen.runs_a_tool && profiles >= seen.own_programs;
        Ok(Trace {
            binary: binary.key(),
            test: test.to_string(),
            complete,
            reads: seen.reads,
            functions,
        })
    }
}
