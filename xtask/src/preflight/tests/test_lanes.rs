use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

use super::super::failed_tests::detail_lines;
use super::super::step_timing::{Timing, SLOWEST_PREFIX};
use super::super::steps::{FULL_TEST_ARGS, HEAVY_TEST_PASSES, XTASK_TEST_ARGS};
use super::super::test_lanes::*;

const FREE_AT_STUDY_MIB: u64 = 20275;

fn binary(package: &str, name: &str) -> Binary {
    Binary {
        package: package.to_string(),
        version: "0.1.0".to_string(),
        name: name.to_string(),
        unit: false,
        exe: PathBuf::from(format!("target/debug/deps/{name}-0123456789abcdef")),
        manifest: PathBuf::from(format!("{package}/Cargo.toml")),
        source: format!("tests/{name}.rs"),
    }
}

fn finished(binary: &Binary, passed: bool) -> Finished {
    Finished {
        binary: binary.clone(),
        passed,
        output: b"test result: ok. 1 passed; 0 failed; finished in 2.00s\n".to_vec(),
        secs: 2.0,
    }
}

#[test]
fn the_switch_picks_the_serial_path_one_pool_or_the_lanes() {
    let free = || Some(FREE_AT_STUDY_MIB);
    assert_eq!(choose(FULL_TEST_ARGS, Some("0"), false, free), Ok(None));
    assert_eq!(
        choose(FULL_TEST_ARGS, Some("4"), false, free),
        Ok(Some(Lanes {
            pool: 4,
            rules: false
        }))
    );
    assert_eq!(
        choose(FULL_TEST_ARGS, Some("2"), true, free),
        Ok(Some(Lanes {
            pool: 2,
            rules: false
        }))
    );
    assert!(choose(FULL_TEST_ARGS, Some("four"), false, free).is_err());
    assert_eq!(
        choose(FULL_TEST_ARGS, None, false, free),
        Ok(Some(Lanes {
            pool: 3,
            rules: true
        }))
    );
    assert_eq!(choose(FULL_TEST_ARGS, None, true, free), Ok(None));
    assert_eq!(choose(FULL_TEST_ARGS, None, false, || None), Ok(None));
    assert_eq!(choose(XTASK_TEST_ARGS, Some("4"), false, free), Ok(None));
}

#[test]
fn free_memory_below_two_lanes_keeps_the_serial_path() {
    let two = RESERVE_MIB + 2 * MIB_PER_LANE;
    assert_eq!(lanes_for(two - 1), 1);
    assert_eq!(lanes_for(two), 2);
    assert_eq!(lanes_for(u64::MAX), MAX_LANES);
    assert_eq!(
        choose(FULL_TEST_ARGS, None, false, || Some(two - 1)),
        Ok(None)
    );
    assert_eq!(
        choose(FULL_TEST_ARGS, None, false, || Some(two)),
        Ok(Some(Lanes {
            pool: 1,
            rules: true
        }))
    );
    assert_eq!(
        available_mib("MemTotal: 32000000 kB\nMemAvailable:   2097152 kB\n"),
        Some(2048)
    );
}

#[test]
fn cargo_artifacts_give_the_test_executables_and_their_packages() {
    let json = [
        r#"{"reason":"compiler-artifact","package_id":"path+file:///w/core#iqleb-core@0.1.0","manifest_path":"/w/core/Cargo.toml","target":{"kind":["lib"],"name":"iqleb_core","src_path":"/w/core/src/lib.rs"},"profile":{"test":true},"executable":"/w/target/debug/deps/iqleb_core-0123456789abcdef"}"#,
        r#"{"reason":"compiler-artifact","package_id":"path+file:///w/xtask#0.1.0","manifest_path":"/w/xtask/Cargo.toml","target":{"kind":["test"],"name":"agent_skills","src_path":"/w/xtask/tests/agent_skills.rs"},"profile":{"test":true},"executable":"/w/target/debug/deps/agent_skills-0123456789abcdef"}"#,
        r#"{"reason":"compiler-artifact","package_id":"path+file:///w/core#iqleb-core@0.1.0","manifest_path":"/w/core/Cargo.toml","target":{"kind":["lib"],"name":"iqleb_core","src_path":"/w/core/src/lib.rs"},"profile":{"test":false},"executable":null}"#,
        r#"{"reason":"compiler-artifact","package_id":"path+file:///w/cli#iqleb-cli@0.1.0","manifest_path":"/w/cli/Cargo.toml","target":{"kind":["example"],"name":"demo","src_path":"/w/cli/examples/demo.rs"},"profile":{"test":false},"executable":"/w/target/debug/examples/demo"}"#,
        r#"{"reason":"build-finished","success":true}"#,
        "not json",
    ]
    .join("\n");

    let found = binaries(&json);

    assert_eq!(found.len(), 2);
    assert_eq!(found[0].key(), "iqleb-core iqleb_core");
    assert!(found[0].unit);
    assert_eq!(
        found[0].running_line(),
        format!(
            "     Running unittests {} (/w/target/debug/deps/iqleb_core-0123456789abcdef)",
            Path::new("src/lib.rs").display()
        )
    );
    assert_eq!(found[1].key(), "xtask agent_skills");
    assert_eq!(found[1].version, "0.1.0");
    assert!(!found[1].unit);
}

#[test]
fn the_seconds_record_stays_in_the_profile_folder_for_either_cargo_layout() {
    let record = Path::new("w/target/debug/iqleb-test-lane-seconds.txt");
    for exe in [
        "w/target/debug/deps/integration-0123456789abcdef",
        "w/target/debug/build/iqleb-core/0123456789abcdef/out/integration-0123456789abcdef",
    ] {
        assert_eq!(seconds_file(Path::new(exe)).as_deref(), Some(record));
    }
}

#[test]
fn heavy_and_timed_binaries_share_the_serial_lane_and_cli_with_xtask_runs_as_one_job() {
    let all = vec![
        binary("iqleb-core", "integration"),
        binary("iqleb-core", "sqlite_refusals"),
        binary("xtask", "xtask"),
        binary("iqleb-cli", "integration"),
        binary("xtask", "agent_skills"),
        binary("iqleb-image", "integration"),
        binary("iqleb-core", "claim_sweep"),
        binary("iqleb-core", "roundtrip_props"),
        binary("iqleb-formats", "integration"),
    ];
    let seconds: BTreeMap<String, f64> = [
        ("iqleb-core integration", 230.0),
        ("iqleb-image integration", 40.0),
        ("iqleb-cli integration", 300.0),
        ("xtask xtask", 100.0),
        ("xtask agent_skills", 250.0),
        ("iqleb-core roundtrip_props", 500.0),
    ]
    .into_iter()
    .map(|(key, secs)| (key.to_string(), secs))
    .collect();

    let (serial, pool) = arrange(all.clone(), true, &seconds);

    let keys = |list: &[Binary]| list.iter().map(Binary::key).collect::<Vec<_>>();
    assert_eq!(
        keys(&serial),
        [
            "iqleb-core sqlite_refusals",
            "iqleb-core claim_sweep",
            "iqleb-core integration",
            "iqleb-image integration"
        ]
    );
    let jobs: Vec<Vec<String>> = pool.iter().map(|job| keys(job)).collect();
    assert_eq!(
        jobs,
        [
            vec!["iqleb-formats integration".to_string()],
            vec![
                "iqleb-cli integration".to_string(),
                "xtask xtask".to_string(),
                "xtask agent_skills".to_string()
            ],
            vec!["iqleb-core roundtrip_props".to_string()],
        ]
    );

    let (serial, pool) = arrange(all, false, &seconds);
    assert!(serial.is_empty());
    assert_eq!(pool.len(), 7);
}

#[test]
fn every_prebuilt_heavy_binary_of_core_runs_serially_and_its_cli_namesake_does_not() {
    for name in HEAVY_TEST_PASSES.concat() {
        assert!(binary("iqleb-core", name).runs_serially(), "{name}");
    }
    assert!(!binary("iqleb-cli", "integration").runs_serially());
}

#[test]
fn a_sweep_leaves_the_processors_of_the_other_lanes_free() {
    let lanes = |pool, rules| Lanes { pool, rules };
    assert_eq!(sweep_workers(32, &lanes(3, true), 4), 20);
    assert_eq!(sweep_workers(32, &lanes(4, false), 4), 20);
    assert_eq!(sweep_workers(32, &lanes(1, false), 4), 32);
    assert_eq!(sweep_workers(8, &lanes(3, true), 4), 1);
}

#[test]
fn the_lanes_overlap_but_never_two_serial_lane_or_two_chained_binaries() {
    let all = vec![
        binary("iqleb-core", "integration"),
        binary("iqleb-core", "integration_documents"),
        binary("iqleb-core", "iqleb_core"),
        binary("iqleb-image", "integration"),
        binary("iqleb-core", "integration_media"),
        binary("xtask", "xtask"),
        binary("xtask", "agent_skills"),
        binary("xtask", "merge_check"),
        binary("iqleb-cli", "integration"),
        binary("iqleb-core", "roundtrip_props"),
        binary("iqleb-formats", "integration"),
    ];
    let (serial, pool) = arrange(all, true, &BTreeMap::new());
    let serial_keys: Vec<String> = serial.iter().map(Binary::key).collect();
    assert_eq!(serial_keys.len(), 5);
    let state = Mutex::new((Vec::<String>::new(), 0usize, 0usize, 0usize));
    let mut done = Vec::new();

    schedule(
        serial,
        pool,
        3,
        |binary| {
            {
                let mut state = state.lock().unwrap();
                state.0.push(binary.key());
                let serial = state
                    .0
                    .iter()
                    .filter(|key| serial_keys.contains(key))
                    .count();
                let chained = state
                    .0
                    .iter()
                    .filter(|key| key.starts_with("xtask ") || key.starts_with("iqleb-cli "))
                    .count();
                let running = state.0.len();
                state.1 = state.1.max(serial);
                state.2 = state.2.max(chained);
                state.3 = state.3.max(running);
            }
            std::thread::sleep(Duration::from_millis(50));
            let mut state = state.lock().unwrap();
            let at = state.0.iter().position(|key| *key == binary.key()).unwrap();
            state.0.remove(at);
            finished(binary, true)
        },
        |finished| done.push(finished.binary.key()),
    );

    let state = state.into_inner().unwrap();
    assert_eq!(done.len(), 11);
    assert_eq!(state.1, 1, "two serial-lane binaries overlapped");
    assert_eq!(state.2, 1, "two xtask or iqleb-cli binaries overlapped");
    assert!(
        state.3 >= 2,
        "the serial lane and the pool never overlapped"
    );
}

#[test]
fn a_binary_that_fails_in_a_lane_is_rerun_alone_and_the_step_still_fails() {
    let flaky = binary("iqleb-core", "sqlite_refusals");
    let broken = binary("iqleb-core", "claim_sweep");
    let failed_line = "      failed: tests/sqlite_refusals.rs::refuses".to_string();
    let mut out = Vec::new();

    let error = reruns(
        &[flaky.clone(), broken.clone()],
        vec![failed_line.clone()],
        |binary| finished(binary, *binary == flaky),
        &mut out,
    )
    .unwrap_err();

    assert!(error.starts_with(&format!(
        "`cargo {}` failed in lanes: iqleb-core sqlite_refusals, iqleb-core claim_sweep\n",
        FULL_TEST_ARGS.join(" ")
    )));
    assert_eq!(
        detail_lines(&error),
        [
            failed_line.as_str(),
            "      rerun alone: iqleb-core sqlite_refusals passed",
            "      rerun alone: iqleb-core claim_sweep failed",
        ]
    );
    let printed = String::from_utf8(out).unwrap();
    assert_eq!(printed.matches("rerun alone: ").count(), 2);
    assert!(!printed.contains("Running"));
    assert_eq!(
        reruns(
            &[],
            Vec::new(),
            |binary| finished(binary, false),
            &mut Vec::new()
        ),
        Ok(())
    );
}

#[test]
fn a_binary_that_passes_when_rerun_alone_still_fails_the_step() {
    let flaky = binary("iqleb-core", "sqlite_refusals");

    let result = reruns(
        std::slice::from_ref(&flaky),
        Vec::new(),
        |binary| finished(binary, true),
        &mut Vec::new(),
    );

    let error = result.unwrap_err();
    assert_eq!(
        detail_lines(&error),
        ["      rerun alone: iqleb-core sqlite_refusals passed"]
    );
}

#[test]
fn a_lane_block_feeds_the_slowest_lines_like_a_cargo_run() {
    let mut timing = Timing::default();
    let block = format!(
        "{}\ntest result: ok. 3 passed; 0 failed; finished in 41.50s\n",
        binary("iqleb-core", "claim_sweep").running_line()
    );
    for line in block.split_inclusive('\n') {
        timing.push_line(line, 1.0);
    }

    assert_eq!(
        timing.slowest_lines(),
        [format!("{SLOWEST_PREFIX}claim_sweep 41.5 s")]
    );
}

#[test]
fn lane_blocks_in_any_order_name_shared_binaries_by_their_own_package() {
    let mut timing = Timing::default();
    for (package, unit, secs) in [
        ("xtask", true, 1),
        ("iqleb-core", false, 3),
        ("iqleb-cli", false, 2),
    ] {
        let mut block = binary(package, if unit { package } else { "integration" });
        block.unit = unit;
        timing.set_package(package);
        timing.push_line(&block.running_line(), 1.0);
        timing.push_line(&format!("test result: ok. finished in {secs}.00s"), 1.0);
    }

    assert_eq!(
        timing.slowest_lines(),
        [
            "iqleb_core/integration 3.0",
            "iqleb_cli/integration 2.0",
            "xtask 1.0"
        ]
        .map(|line| format!("{SLOWEST_PREFIX}{line} s"))
    );
}

#[test]
fn a_binary_that_stops_early_reports_its_exit_status_on_its_own_line() {
    let mut stopped = binary("xtask", "xtask");
    stopped.manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
    stopped.exe = PathBuf::from("rustc");

    let run = execute(&stopped, &[], Some(4), None);

    assert!(!run.passed);
    let output = String::from_utf8(run.output).unwrap();
    assert!(
        output.contains("\nprocess didn't exit successfully: `rustc` (exit "),
        "{output}"
    );
}

#[test]
fn every_core_test_that_reads_the_clock_runs_in_the_serial_lane() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let tests = root.join("core/tests");
    let manifest = std::fs::read_to_string(root.join("core/Cargo.toml")).unwrap();
    let registries: Vec<(String, String)> = std::fs::read_dir(&tests)
        .unwrap()
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            let stem = name.strip_prefix("integration")?.strip_suffix(".rs")?;
            Some((
                format!("integration{stem}"),
                std::fs::read_to_string(entry.path()).ok()?,
            ))
        })
        .collect();
    let mut timed = Vec::new();
    let mut stack = vec![tests.clone()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap_or_default();
            let reads_clock = text.contains("Instant::now()") || text.contains(".elapsed()");
            if path.extension().is_some_and(|ext| ext == "rs") && reads_clock {
                timed.push(path);
            }
        }
    }
    assert!(!timed.is_empty());
    for path in timed {
        let relative = path.strip_prefix(&tests).unwrap();
        let first = relative.components().next().unwrap().as_os_str();
        let stem = first.to_string_lossy().trim_end_matches(".rs").to_string();
        let owner = if manifest.contains(&format!("name = \"{stem}\"")) {
            stem.clone()
        } else {
            registries
                .iter()
                .find(|(_, text)| text.contains(&format!("mod {stem};")))
                .map(|(name, _)| name.clone())
                .unwrap_or_else(|| panic!("{}: no binary owns it", path.display()))
        };
        assert!(
            binary("iqleb-core", &owner).runs_serially(),
            "{} reads the clock and runs in {owner}",
            path.display()
        );
    }
}

fn sample(began: f64, ended: f64, free_mib: Option<u64>) -> Sample {
    Sample {
        began,
        ended,
        free_mib,
    }
}

fn span(package: &str, name: &str, start: f64, end: f64) -> Span {
    Span {
        binary: binary(package, name),
        start,
        end,
        passed: true,
    }
}

#[test]
fn the_report_setting_admits_exactly_what_the_default_admits() {
    let two = RESERVE_MIB + 2 * MIB_PER_LANE;
    for free in [None, Some(two - 1), Some(two), Some(FREE_AT_STUDY_MIB)] {
        for hosted in [false, true] {
            assert_eq!(
                choose(FULL_TEST_ARGS, Some(REPORT_SETTING), hosted, || free),
                choose(FULL_TEST_ARGS, None, hosted, || free),
                "{free:?} {hosted}"
            );
        }
    }
    assert_eq!(
        choose(XTASK_TEST_ARGS, Some(REPORT_SETTING), false, || Some(two)),
        Ok(None)
    );
}

#[test]
fn the_report_says_why_it_fell_back_to_the_serial_path() {
    assert_eq!(
        serial_reason(true, None),
        "lane evidence: serial path: CI is set"
    );
    assert_eq!(
        serial_reason(false, None),
        "lane evidence: serial path: free memory was not read"
    );
    assert_eq!(
        serial_reason(false, Some(100)),
        "lane evidence: serial path: 100 MiB free, two lanes need 10956 MiB"
    );
}

#[test]
fn only_overlapping_binaries_of_one_exclusive_group_collide() {
    let spans = [
        span("iqleb-core", "claim_sweep", 0.0, 10.0),
        span("iqleb-core", "integration_media", 5.0, 15.0),
        span("iqleb-core", "integration", 15.0, 20.0),
        span("xtask", "xtask", 0.0, 10.0),
        span("iqleb-cli", "integration", 9.0, 12.0),
        span("iqleb-formats", "integration", 0.0, 30.0),
    ];
    let pair = |one: &str, other: &str| (one.to_string(), other.to_string());
    assert_eq!(
        collisions(&spans),
        [
            pair("iqleb-core claim_sweep", "iqleb-core integration_media"),
            pair("xtask xtask", "iqleb-cli integration"),
        ]
    );
}

#[test]
fn the_report_gives_each_binary_its_class_neighbours_and_lowest_memory() {
    let mut media = span("iqleb-core", "integration_media", 0.0, 20.0);
    media.passed = false;
    let spans = [
        media,
        span("iqleb-core", "roundtrip_props", 10.0, 12.0),
        span("iqleb-core", "claim_sweep", 20.0, 21.0),
    ];
    let measured = BTreeSet::from(["iqleb-core integration_media".to_string()]);
    let samples = [
        sample(0.0, 0.5, Some(9000)),
        sample(10.5, 11.0, Some(7000)),
        sample(19.0, 19.5, None),
    ];

    let text = evidence(3, 32, Some(2), &measured, &spans, &samples);

    for line in [
        "pool\t3",
        "cpus\t32",
        "test_threads\t2",
        "samples\t3",
        "unread_samples\t1",
        "lowest_free_mib\t7000",
        "iqleb-core integration_media\theavy\ttrue\tfalse\t0.0\t20.0\t7000\tiqleb-core roundtrip_props",
        "iqleb-core roundtrip_props\tpool\tfalse\ttrue\t10.0\t12.0\t7000\tiqleb-core integration_media",
        "iqleb-core claim_sweep\ttimed\tfalse\ttrue\t20.0\t21.0\tnot read\t",
    ] {
        assert!(text.lines().any(|seen| seen == line), "{line}\n{text}");
    }
    assert!(!text.contains("collision"));
}

fn returns<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || sender.send(work()));
    receiver
        .recv_timeout(Duration::from_secs(60))
        .expect("the work did not return")
}

#[test]
fn the_sampler_records_unread_memory_and_stops_with_the_work() {
    let reads = Arc::new(AtomicU64::new(0));
    let counted = Arc::clone(&reads);

    let (result, samples) = returns(move || {
        sampled(
            Duration::MAX,
            Instant::now(),
            move || {
                counted.fetch_add(1, Ordering::SeqCst);
                None
            },
            || 7,
        )
    });

    assert_eq!(result, 7);
    assert_eq!(samples.len(), 1);
    assert_eq!(samples[0].free_mib, None);
    assert_eq!(reads.load(Ordering::SeqCst), 1);
}

#[test]
fn work_that_panics_does_not_leave_the_sampler_running() {
    let panicked = returns(|| {
        std::panic::catch_unwind(|| {
            sampled(
                Duration::MAX,
                Instant::now(),
                || Some(1),
                || panic!("lane run failed"),
            )
        })
        .is_err()
    });

    assert!(panicked);
}

#[test]
fn a_report_that_cannot_be_written_is_said_and_changes_nothing_else() {
    let missing = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("no-such-folder")
        .join("evidence.txt");
    let mut out = Vec::new();

    write_evidence(&missing, "pool\t1\n", &mut out);

    let said = String::from_utf8(out).unwrap();
    assert!(
        said.starts_with("lane evidence: could not write "),
        "{said}"
    );
    assert!(!missing.exists());
}

#[test]
fn a_memory_read_that_crosses_a_binary_boundary_belongs_to_neither_binary() {
    let spans = [
        span("iqleb-core", "integration_media", 0.0, 10.0),
        span("iqleb-core", "integration", 10.0, 20.0),
    ];
    let samples = [sample(9.0, 11.0, Some(100))];

    let text = evidence(3, 32, None, &BTreeSet::new(), &spans, &samples);

    assert!(text.lines().any(|line| line == "lowest_free_mib\t100"));
    for name in ["integration_media", "integration"] {
        let line = text
            .lines()
            .find(|line| line.starts_with(&format!("iqleb-core {name}\t")))
            .unwrap();
        assert_eq!(line.split('\t').nth(6), Some("not read"), "{line}");
    }
}

#[test]
fn a_sample_spans_the_whole_memory_read() {
    let (_, samples) = sampled(
        Duration::from_secs(60),
        Instant::now(),
        || {
            std::thread::sleep(Duration::from_millis(100));
            Some(1)
        },
        || (),
    );

    assert!(samples[0].ended - samples[0].began >= 0.09);
}

#[test]
fn a_probe_that_hangs_is_stopped_and_reads_as_unread() {
    let hung = returns(|| {
        let mut hanging = Command::new("rustc");
        hanging.arg("-").stdin(Stdio::piped());
        bounded_stdout(&mut hanging, Duration::from_millis(200))
    });

    assert_eq!(hung, None);

    let mut answering = Command::new("rustc");
    answering.arg("--version");
    assert!(bounded_stdout(&mut answering, Duration::from_secs(60))
        .is_some_and(|out| out.starts_with(b"rustc ")));
}
