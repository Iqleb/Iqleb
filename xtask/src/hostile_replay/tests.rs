#[cfg(unix)]
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use super::archives::{deflate_zeros, gif_frames};
use super::cases::{Case, Expect, CASES};
use super::fixtures::{
    avro_nested_items, avro_oversized_value_after, avro_snappy_declared_length, csv_long_line,
    csv_wide_names, json_nested_repeated_key, json_record_repeated_key, json_records,
    json_wide_keys, json_wrapper_repeated_key, jsonl_mixed_records, parquet_wide_header,
    parquet_zstd_page,
};
use super::spawn::Observed;
use super::{failures, kill_after, outcome, parse, scratch_dir, select, KILL_GRACE};
#[cfg(unix)]
use super::{replay, run};

#[cfg(windows)]
mod windows_child;

fn observed(stdout: &str, ok: bool, rss: u64, secs: f64) -> Observed {
    Observed {
        truncated: false,
        exited_ok: ok,
        signal: None,
        stdout: stdout.into(),
        peak_rss_mb: rss,
        secs,
    }
}

fn case(expect: Expect) -> Case {
    Case {
        reader: "r",
        name: "n",
        file: "f",
        to: "csv",
        page: "",
        budget_mb: 100,
        max_rss_mb: 64,
        max_ms: 10_000,
        says: "",
        expect,
        build: Vec::new,
    }
}

#[test]
fn the_error_kind_in_the_json_report_names_the_outcome() {
    let report = r#"{"results":[{"status":"failed","errorKind":"needs-memory"}]}"#;
    assert_eq!(outcome(&observed(report, false, 1, 1.0)), "needs-memory");
    assert_eq!(outcome(&observed("{}", true, 1, 1.0)), "converts");
    assert_eq!(outcome(&observed("", false, 1, 1.0)), "failed-without-kind");
}

#[test]
fn a_signal_is_its_own_outcome() {
    let mut killed = observed("", false, 1, 1.0);
    killed.signal = Some(6);
    assert_eq!(outcome(&killed), "signal-6");
}

#[test]
fn a_changed_outcome_fails() {
    let ok = observed("{}", true, 1, 1.0);
    assert!(failures(&case(Expect::Converts), &ok).is_empty());
    assert_eq!(
        failures(&case(Expect::Refuses("needs-memory")), &ok).len(),
        1
    );
}

#[test]
fn peak_rss_at_the_case_limit_passes_and_one_over_fails() {
    let at = observed("{}", true, 64, 1.0);
    let over = observed("{}", true, 65, 1.0);
    assert!(failures(&case(Expect::Converts), &at).is_empty());
    assert_eq!(failures(&case(Expect::Converts), &over).len(), 1);
}

#[test]
fn wall_time_at_the_bound_passes_and_past_it_fails() {
    let at = observed("{}", true, 1, 10.0);
    let over = observed("{}", true, 1, 10.5);
    assert!(failures(&case(Expect::Converts), &at).is_empty());
    assert_eq!(failures(&case(Expect::Converts), &over).len(), 1);
}

#[test]
fn every_fixture_builds_and_case_names_are_unique_per_reader() {
    let mut seen = std::collections::BTreeSet::new();
    for case in CASES {
        assert!(!(case.build)().is_empty(), "{}", case.name);
        assert!(seen.insert((case.reader, case.name)), "{}", case.name);
    }
}

#[test]
fn a_reader_filter_keeps_only_that_reader_and_none_keeps_all() {
    assert_eq!(select(None).len(), CASES.len());
    let parquet = select(Some("parquet"));
    assert!(!parquet.is_empty() && parquet.len() < CASES.len());
    assert!(parquet.iter().all(|case| case.reader == "parquet"));
    assert!(select(Some("no-such-reader")).is_empty());
}

#[cfg(unix)]
mod child {
    use super::super::spawn::unix::mib_ceil;
    use super::super::spawn::{measure, run};
    use std::path::Path;
    use std::time::Duration;

    fn sh(script: &str, cap_mb: u64, kill_secs: u64) -> super::Observed {
        let _serial = super::SPAWNING
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        run(
            Path::new("/bin/sh"),
            &["-c".to_string(), script.to_string()],
            77,
            cap_mb,
            Duration::from_secs(kill_secs),
        )
        .unwrap()
    }

    #[test]
    fn resident_size_rounds_up_to_whole_mebibytes() {
        assert_eq!(mib_ceil(0, 1024), 0);
        assert_eq!(mib_ceil(1, 1024), 1);
        assert_eq!(mib_ceil(1024, 1024), 1);
        assert_eq!(mib_ceil(1025, 1024), 2);
    }

    fn alive(pid: &str) -> bool {
        let listed = std::process::Command::new("ps")
            .args(["-o", "stat=", "-p", pid.trim()])
            .output()
            .unwrap();
        let state = String::from_utf8_lossy(&listed.stdout);
        !state.trim().is_empty() && !state.trim().starts_with('Z')
    }

    fn dies_within(pid: &str, limit: Duration) -> bool {
        let deadline = std::time::Instant::now() + limit;
        while alive(pid) {
            if std::time::Instant::now() >= deadline {
                return false;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        true
    }

    #[test]
    fn a_pending_kill_is_waited_for_and_a_survivor_is_reported() {
        let mut child = std::process::Command::new("sleep")
            .arg("601")
            .spawn()
            .unwrap();
        let pid = child.id().to_string();
        assert!(!dies_within(&pid, Duration::from_millis(100)));
        let target = pid.clone();
        let killer = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(200));
            std::process::Command::new("kill")
                .args(["-9", &target])
                .status()
                .unwrap();
        });
        assert!(dies_within(&pid, Duration::from_secs(10)));
        killer.join().unwrap();
        child.wait().unwrap();
    }

    #[test]
    fn a_grandchild_holding_the_pipe_is_killed_with_its_group() {
        let started = std::time::Instant::now();
        let killed = sh("sleep 601 & echo $!; wait", 4096, 1);
        assert_eq!(killed.signal, Some(9));
        assert!(started.elapsed().as_secs() < 30);
        assert!(!killed.stdout.trim().is_empty());
        assert!(
            dies_within(&killed.stdout, Duration::from_secs(10)),
            "grandchild {} outlived the run",
            killed.stdout
        );
    }

    #[test]
    fn a_grandchild_left_behind_by_a_child_that_exits_is_killed_too() {
        let started = std::time::Instant::now();
        let left = sh("sleep 601 & echo $!", 4096, 60);
        assert!(left.exited_ok);
        assert!(started.elapsed().as_secs() < 30);
        assert!(
            dies_within(&left.stdout, Duration::from_secs(10)),
            "grandchild {} outlived the run",
            left.stdout
        );
    }

    #[test]
    fn output_past_the_cap_is_cut_and_reported() {
        let loud = sh("head -c 9000000 /dev/zero", 4096, 60);
        assert!(loud.truncated);
        assert_eq!(loud.stdout.len(), super::super::spawn::OUTPUT_CAP_BYTES);
        assert!(!sh("echo small", 4096, 60).truncated);
        let cap = super::super::spawn::OUTPUT_CAP_BYTES;
        let at = sh(&format!("head -c {cap} /dev/zero"), 4096, 60);
        assert!(!at.truncated && at.stdout.len() == cap);
        let over = sh(&format!("head -c {} /dev/zero", cap + 1), 4096, 60);
        assert!(over.truncated && over.stdout.len() == cap);
    }

    #[test]
    fn the_exit_status_stdout_and_budget_environment_reach_the_report() {
        let ok = sh("echo $IQLEB_MEMORY_BUDGET_MB", 4096, 30);
        assert!(ok.exited_ok && ok.signal.is_none());
        assert_eq!(ok.stdout.trim(), "77");
        assert!(!sh("exit 3", 4096, 30).exited_ok);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn the_address_space_cap_is_applied_in_kibibytes_of_the_requested_mebibytes() {
        assert_eq!(sh("ulimit -v", 2048, 30).stdout.trim(), "2097152");
    }

    #[test]
    fn a_child_past_the_kill_time_dies_by_signal_nine() {
        let killed = sh("exec sleep 60", 4096, 1);
        assert_eq!(killed.signal, Some(9));
        assert!(killed.secs < 20.0);
    }

    #[test]
    fn the_peak_resident_size_is_read_from_the_reaped_child() {
        let big = sh(
            "x=$(head -c 40000000 /dev/zero | tr '\\0' a); echo ${#x}",
            4096,
            60,
        );
        assert!(big.peak_rss_mb >= 38, "{}", big.peak_rss_mb);
        assert!(big.peak_rss_mb < 600, "{}", big.peak_rss_mb);
    }

    const ALONE: &str = "IQLEB_SMALL_CHILD_ALONE";

    #[test]
    fn a_small_child_does_not_take_over_the_peak_of_its_parent() {
        let _serial = super::SPAWNING
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if std::env::var_os(ALONE).is_none() {
            let name = "hostile_replay::tests::child::a_small_child_does_not_take_over_the_peak_of_its_parent";
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", name, "--nocapture"])
                .env(ALONE, "1")
                .stdin(std::process::Stdio::null())
                .output()
                .unwrap();
            let stdout = String::from_utf8_lossy(&output.stdout);
            let stderr = String::from_utf8_lossy(&output.stderr);
            assert!(
                output.status.success() && stdout.contains("1 passed"),
                "{stdout}{stderr}"
            );
            return;
        }
        let block = std::hint::black_box(vec![1u8; 200 << 20]);
        assert_eq!(block.iter().step_by(4096).count(), 200 << 8);
        drop(block);
        let mut command = std::process::Command::new("true");
        command.stdin(std::process::Stdio::null());
        let small = measure(command, Duration::from_secs(60)).unwrap();
        assert_eq!(small.exit_code, Some(0));
        assert!(small.peak_bytes < 100 << 20, "{}", small.peak_bytes);
    }
}

#[cfg(unix)]
static SPAWNING: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[cfg(unix)]
fn fake_exe(dir: &Path, stdout: &str, code: i32) -> PathBuf {
    let path = dir.join("fake-iqleb");
    crate::exec_ready::write_executable(
        &path,
        &format!("#!/bin/sh\nprintf '%s' '{stdout}'\nexit {code}\n"),
    );
    path
}

#[cfg(unix)]
fn replayed(
    cases: &[&Case],
    stdout: &str,
    code: i32,
    verbose: bool,
) -> (Result<(), String>, String) {
    let _serial = SPAWNING
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let dir = tempfile::tempdir().unwrap();
    let exe = fake_exe(dir.path(), stdout, code);
    let mut out = Vec::new();
    let result = replay(cases, &exe, dir.path(), verbose, KILL_GRACE, &mut out);
    (result, String::from_utf8(out).unwrap())
}

#[cfg(unix)]
mod replaying {
    use super::*;

    const REFUSED: &str = r#"{"results":[{"errorKind":"needs-memory","error":"too big","errorFields":{"detailTag":"memory-requirement"}}]}"#;

    fn with_build(case: Case) -> Case {
        Case {
            build: || b"x".to_vec(),
            max_rss_mb: 4096,
            ..case
        }
    }

    #[test]
    fn matching_cases_pass_with_a_summary_and_a_zero_status() {
        let first = with_build(case(Expect::Converts));
        let second = with_build(case(Expect::Converts));
        let (result, out) = replayed(&[&first, &second], "{}", 0, false);
        assert_eq!(result, Ok(()));
        assert!(
            out.contains("hostile-replay: 2 passed, 0 failed in"),
            "{out}"
        );
        assert!(out.contains("PASS"), "{out}");
        assert!(out.contains("/4096 "), "{out}");
        assert!(out.contains("/10000 "), "{out}");
    }

    #[test]
    fn a_changed_outcome_fails_the_run_and_counts_it() {
        let moved = with_build(case(Expect::Refuses("needs-memory/memory-requirement")));
        let same = with_build(case(Expect::Converts));
        let (result, out) = replayed(&[&moved, &same], "{}", 0, false);
        assert_eq!(
            result,
            Err("1 hostile case(s) changed outcome or limits".to_string())
        );
        assert!(
            out.contains("hostile-replay: 1 passed, 1 failed in"),
            "{out}"
        );
        assert!(
            out.contains("FAIL outcome converts, expected needs-memory/memory-requirement"),
            "{out}"
        );
    }

    #[test]
    fn a_refusal_is_named_by_kind_and_tag_and_verbose_prints_its_message() {
        let refused = with_build(case(Expect::Refuses("needs-memory/memory-requirement")));
        let (result, out) = replayed(&[&refused], REFUSED, 1, true);
        assert_eq!(result, Ok(()));
        assert!(out.contains("needs-memory/memory-requirement"), "{out}");
        assert!(out.contains("    too big"), "{out}");
        let (_, quiet) = replayed(&[&refused], REFUSED, 1, false);
        assert!(!quiet.contains("too big"), "{quiet}");
    }

    #[test]
    fn a_message_that_lacks_the_expected_words_fails() {
        let mut wanting = with_build(case(Expect::Refuses("needs-memory/memory-requirement")));
        wanting.says = "something else";
        let (result, out) = replayed(&[&wanting], REFUSED, 1, false);
        assert!(result.is_err());
        assert!(out.contains("message lacks 'something else'"), "{out}");
        wanting.says = "too big";
        assert_eq!(replayed(&[&wanting], REFUSED, 1, false).0, Ok(()));
    }

    #[test]
    fn an_unknown_reader_or_flag_is_a_usage_error() {
        let reader = run(&["--reader".to_string(), "no-such-reader".to_string()]);
        assert!(reader.unwrap_err().contains("no case for reader"));
        let flag = run(&["--bogus".to_string()]);
        assert!(flag.unwrap_err().contains("unknown flag '--bogus'"));
        let missing = run(&["--exe".to_string()]);
        assert!(missing.unwrap_err().contains("--exe needs a value"));
    }
}

#[cfg(unix)]
fn script_exe(dir: &Path, body: &str) -> PathBuf {
    let exe = dir.join("script-exe");
    crate::exec_ready::write_executable(
        &exe,
        &format!("#!/bin/sh\n[ \"$1\" = --ready ] && exit 0\n{body}\n"),
    );
    exe
}

#[cfg(target_os = "linux")]
#[test]
fn the_replay_runs_each_child_under_the_production_address_space_cap() {
    let probe = Case {
        build: || b"x".to_vec(),
        max_rss_mb: 4096,
        ..case(Expect::Refuses("k"))
    };
    let dir = tempfile::tempdir().unwrap();
    let _serial = SPAWNING
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let exe = script_exe(
        dir.path(),
        r#"printf '{"results":[{"errorKind":"k","error":"cap %s","errorFields":{}}]}' "$(ulimit -v)"; exit 1"#,
    );
    let mut out = Vec::new();
    replay(&[&probe], &exe, dir.path(), true, KILL_GRACE, &mut out).unwrap();
    let out = String::from_utf8(out).unwrap();
    assert!(out.contains("cap 3145728"), "{out}");
}

#[cfg(unix)]
#[test]
fn a_child_slower_than_its_bound_fails_by_time_and_is_not_killed_at_the_bound() {
    let slow = Case {
        build: || b"x".to_vec(),
        max_rss_mb: 4096,
        max_ms: 300,
        ..case(Expect::Converts)
    };
    let dir = tempfile::tempdir().unwrap();
    let _serial = SPAWNING
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let exe = script_exe(dir.path(), "sleep 1; printf '{}'");
    let mut out = Vec::new();
    let result = replay(&[&slow], &exe, dir.path(), false, KILL_GRACE, &mut out);
    let out = String::from_utf8(out).unwrap();
    assert!(result.is_err());
    assert!(out.contains("ms over 300 ms"), "{out}");
    assert!(!out.contains("signal-9"), "{out}");
}

const DIGESTS: &[(&str, &str, &str)] = &[
    (
        "parquet",
        "plain-text-control",
        "cce087a2e18831a287297685b999e1d83ff69e4630dafd68bac19ba1e1eed3fe",
    ),
    (
        "parquet",
        "fixed-length-two-gib-value",
        "6b3202069bc3294b8d98dd851603a2a56892b53b66542a10e68b41293da9af99",
    ),
    (
        "parquet",
        "list-eight-hundred-million-elements",
        "837d106cf89728522023322856f80b2b02ae3fec46458888d5733ad08df869e0",
    ),
    (
        "parquet",
        "dictionary-offsets-past-the-budget",
        "31216bb20db67a9a4575b1cb9a41d5f87cc07e57b018c188060cb233150c8b50",
    ),
    (
        "avro",
        "declared-counts-without-bytes",
        "dd2fb301fa1843f35abd711981b72514d95fd513b0cdebe067d9f5280b4bb19c",
    ),
    (
        "avro",
        "declared-counts-past-the-element-cap",
        "50e3c22906405952b8e41d477488f75b78e4918ebcbc158fccf6cba99ed85d12",
    ),
    (
        "json",
        "bracket-depth-control",
        "5e12c06e2efefe55fdd32e4ef189940e36d5ecb7d4f88758e05d0bcc53fdc64a",
    ),
    (
        "json",
        "bracket-depth-two-hundred-thousand",
        "4326781f35a86cd358525758201ffcb8eb8434589523c57984d65a2813c57dfa",
    ),
    (
        "json",
        "top-level-arrays-two-hundred-thousand",
        "859ff684a5fac25b46c5824b2c606aa4dd539028d750353cd58b752b166fd976",
    ),
    (
        "json",
        "objects-nested-past-inference-depth",
        "4e9ee0bf1e0e22b5821503e3477b67ed3f4e77746ccb491bd1f3014017ab7ed5",
    ),
    (
        "jsonl",
        "bracket-depth-two-hundred-thousand",
        "4c5a3387f9d322bf1b242c9e0c30c2afb955899fbe214b5261485ce6b60f5247",
    ),
    (
        "csv",
        "ordinary-control",
        "07275b1551a2f1ccdfa426eb9e58f8e3d5659370ea4cd1b22474e32a429646c9",
    ),
    (
        "csv",
        "unterminated-quoted-field-64-mib",
        "215e31e05892f840523b93327257fe75906543c6fd29b6d6d27dfdaffebd0ade",
    ),
    (
        "csv",
        "fifty-thousand-columns",
        "ade5e9f01f104379f6147b2c5a26a4e721b4e75c45dddd78d8ba59f58b579666",
    ),
    (
        "avro",
        "map-entries-with-no-value-bytes",
        "7d8443c12b4cd5d42891d31c44faa8d2a9c838f70f66f839b9a26944119ac21c",
    ),
    (
        "avro",
        "one-byte-union-items",
        "80f8ebbb30c5f0edd7b8ac809bcb1346ada0c6375a1470c78f4452c98cff5db3",
    ),
    (
        "avro",
        "fixed-items-of-size-zero",
        "f47928d8d2092563f3de9949b8cfb189e102499c7c6cd96c4ef6c7d4d265ca48",
    ),
    (
        "json",
        "million-fields-in-one-record",
        "a019a63fd874f01dd273ff68244e74c9f719df71d255ff2234d5824262c139ad",
    ),
    (
        "json",
        "wrapper-key-repeated-after-a-million",
        "5a3ff47c17844c147e59b2b94ed15bcdd74995aebfceb0412c5e238eaec42d6b",
    ),
    (
        "json",
        "nested-key-repeated-after-a-million",
        "8ea2ea1ebb4a95ceca90812ae54703d0e5388d143b3ee7c457c6af90d0b26cd6",
    ),
    (
        "csv",
        "unquoted-line-past-64-mib",
        "12175b2ba5a040e840956639ac84f8789aae5f9c3bd70336b1c8d5ba894c4011",
    ),
    (
        "csv",
        "columns-past-the-budget",
        "2e2d897055c48af600b2a1c13f2e3e27f3c574f3c36df74b8e047fbe7c0d5a80",
    ),
    (
        "csv",
        "columns-past-the-fixed-limit",
        "4cffce62408febfdf2638800fcaf761cf4f156583db458fd1b10a3aa62920642",
    ),
    (
        "csv",
        "column-names-past-the-budget",
        "79a33dfad33b6baae1f5cb0ab8ffd88fbd0a464dce4c37106f04b860e4a0af63",
    ),
    (
        "xlsx",
        "repeated-shared-text-flat-memory",
        "cc257a6aac74e2957f02fe4f6ba2ad9344b61ffcb746b242c646b62cca1916c4",
    ),
    (
        "xlsx",
        "declared-uncompressed-size-lie",
        "baf5445523fe6aee70117cc3c6bb17426d699cd3913f164780ee0e0b1f25190a",
    ),
    (
        "xlsx",
        "sheet-part-declares-past-1-gib",
        "2014f0473a2b78fb9e1283cec31a1933603d2774d0f547183842a21e6a274293",
    ),
    (
        "xlsx",
        "dimension-whole-grid-few-cells",
        "05e71ff9496e105f2653bf0dca7ac20390d5479c542315a2277de8068bfbe275",
    ),
    (
        "xlsx",
        "legacy-path-used-range",
        "0a27086bbe191453babf98bf5eee63b9c1cf7d55055d7f0c5b6a54bffa009d26",
    ),
    (
        "xlsx",
        "shared-string-entry-past-16-mib",
        "bf6c040ee4329173dab3978f4c7ab418bfb96b6350ccc1f51992ade7044d7eec",
    ),
    (
        "xlsx",
        "shared-strings-past-the-index-budget",
        "e10d408b67ed18ef9d0e511246e2b5cab68673aed004d728908b92b6babd5ba3",
    ),
    (
        "xlsx",
        "distinct-shared-strings-keep-the-cache-bounded",
        "21157f5f098666caa49300784ef6e42a0c447d0131b3a0257df93817d954725c",
    ),
    (
        "xlsx",
        "legacy-path-open",
        "acc0d5d63c57238bca01ddda1bc9f7e7527f695dc3e3cd5b446b13be2c74e112",
    ),
    (
        "xlsx",
        "inline-cell-past-16-mib",
        "b5b2cb772da36610c5bc57e9a31c4c16360a17fe28cb023c8d92cf83c00f89f9",
    ),
    (
        "xlsx",
        "row-past-the-grid",
        "054830710b75ae802466366949cc700e9b471d2ddac867a539167ef970f5e2ef",
    ),
    (
        "xlsx",
        "wide-dense-rows-keep-the-batch-bounded",
        "41b2b9f8d182adeff81dbf6aecd81e85915fc554243ed81baf972fed937c4b00",
    ),
    (
        "xlsx",
        "cells-in-the-far-corners",
        "ad7e8ada48a1d8ab618ee470a2e22f051f99476a6348866617aa34831288b712",
    ),
    (
        "xlsx",
        "shared-text-of-a-row-past-64-mib",
        "89de61df4df66c263fc115b73d6f3011badbc383cdde5f549bcbb4a3d2dd3453",
    ),
    (
        "xlsx",
        "repeated-shared-text-past-1-gib",
        "dda8518f782c45911cb77aa89c8631e6bfea6c3c82e0d5887f6ed2a47c522556",
    ),
    (
        "docx",
        "declared-uncompressed-size-lie",
        "daa8637e721ba18a991fc3ec957b89a7e4b3f5e9a9f108cbc7b1c84d9679914e",
    ),
    (
        "docx",
        "entry-past-its-expansion-ratio",
        "0be4d52ac3cc61d9595b837cb7ec5ac5b60e1369517e14fbf7d04ee6b8ba0721",
    ),
    (
        "docx",
        "expansion-disagrees-with-declared-size",
        "d29791f115b6c6151fae11bb49247d24be801d15e7b36ad6f8f010690eda8aa9",
    ),
    (
        "docx",
        "entry-past-the-256-mib-cap",
        "989ed23d99a7d558fe55d1720c969f30fa50e2f2507d7e30d493c42a9a3897c8",
    ),
    (
        "docx",
        "table-padded-past-the-node-limit",
        "ad3b42404e22c76320867d63655964d024baea88c36c579b5d8a352079dd9cbd",
    ),
    (
        "zstd",
        "blank-lines-past-the-expansion-floor",
        "060578385104273f0939856c12a3c86ccc706896373b490a9888731027eb90d3",
    ),
    (
        "png",
        "declared-two-billion-square",
        "0b9c75f356ed8c27e4771092e518b5b9ae708001cbcd8a187881490991062e6f",
    ),
    (
        "png",
        "estimate-past-one-gib",
        "78306841379410bdcc76bd927ed01292c9071dbeeac239c31c82ef46f7e0d181",
    ),
    (
        "png",
        "decode-past-the-allocation-cap",
        "9d11dc6310bbfd77b1b1f65087ccddfcfdbff801a4494ea02409cb6f2fb9ef77",
    ),
    (
        "png",
        "gif-working-memory-past-the-cap",
        "85cf9d48ecdf9d4c70ab316e46664fb6d80c9fe3567e9d366acabb0e9053d107",
    ),
    (
        "gif",
        "declared-65535-square",
        "9917b9dcf048d7c2227091d2185dde47a68d02af7a35039215c9096f1d437a82",
    ),
    (
        "jpeg",
        "declared-65535-square",
        "36a1dcfa7d296831f0252a14bc37e082ba21a0f06698ae3b8214a9101e8878fb",
    ),
    (
        "tiff",
        "declared-two-billion-wide",
        "ae8e8be28de053aa6be6ecedda1d5325659777d37e0bb52dda36ab6e7972f6a1",
    ),
    (
        "json",
        "record-past-16-mib",
        "b619b8342c6cfffbc768fe9c1381b428c74aa4eec415f8dbd8edc78abdd5e5e4",
    ),
    (
        "jsonl",
        "line-past-16-mib",
        "b4198bc08ce0c46469d94e0d14d86027c207ab3690323e460565b72b021cb3e9",
    ),
    (
        "json",
        "schema-names-past-1-mib",
        "ebe2b740ec49e4464ae58eca8171af41961981dab023d2a3ce9ba34c6868e782",
    ),
    (
        "json",
        "batch-of-two-mib-records",
        "e8011e09308f5bb97c53a47d04d900a7e96fa04fccdad5f170f26ae4e9f1729b",
    ),
    (
        "jsonl",
        "batch-of-two-mib-lines-in-stringified-column",
        "e70912e8cb690dce5cd5de9802baf4c1cbda032af7418e73be00f1a41a05e15b",
    ),
    (
        "avro",
        "snappy-block-declares-3-5-gib",
        "8c360e6d93cf002d14a349fbbe9feb25623c2a49563c83892cea549cca9266b6",
    ),
    (
        "avro",
        "oversized-value-after-4-million-records",
        "9bf9c0fc246a0530207cfeeab06576a3570237a63dc59a5786a4fe9f3a4c61ae",
    ),
    (
        "parquet",
        "page-past-1-gib-uncompressed",
        "0a6250b461d2f61f8364a88b413261cc45818bfae8147eb2dbc2c23857424886",
    ),
    (
        "parquet",
        "page-header-past-16-mib",
        "26e7058dc307bbc9b21b071be824a11f9d2952ea93ea18431c6de6deb2c3542c",
    ),
    (
        "parquet",
        "levels-in-the-bit-packed-encoding",
        "edb55aefeaffca6098e5a20790bf02fef531dd302a71aadf3566917d5c344cb5",
    ),
    (
        "gif",
        "frame-1000-past-the-pixel-copy-ceiling",
        "6cad38635e7c61f2316efd53a92708f624a0311fe72ce472b5e0c36d092f5bf6",
    ),
    (
        "ods",
        "control",
        "abafb0f3f6104290c1cacd31caa775d4b8f09b112f69b670403c42cd534d20cd",
    ),
    (
        "ods",
        "repeated-cells-whole-grid",
        "2c0658133b8b29ce2d9c129933ab76b2e04f663f2e4aae47752748e69519209b",
    ),
    (
        "ods",
        "repeated-long-text",
        "8156f8bb138bf7e42d9b2a044a5000a6f30a8dc32d5f3a0a2c3aed76d2a56783",
    ),
    (
        "ods",
        "content-past-64-mib",
        "5756c7dd0dfb1c0f14a13662e69d2df5d7361b1b2edda30167be15600c5278f7",
    ),
    (
        "xlsb",
        "control",
        "a8a5d3edf04f1c59ce331ee5f0f892fa4979297986aa50678fb1a4fc7d7dab38",
    ),
    (
        "xlsb",
        "row-past-the-grid-reads-as-empty",
        "1c5a8dbd82e6842463e0152fdd0e6bac651c67bc5c47b83445735e333ed6f1d7",
    ),
    (
        "xlsb",
        "row-past-the-grid-adds-no-cells",
        "e468c761c8830aa9d0889e42323ecfd8408b8186539cd4e4903361b01ddfbe3a",
    ),
    (
        "xlsb",
        "text-cell-past-1-mib",
        "f6c5c17f9ca7185eb7837d149f63886b9ce41bf72cc80eb8286303a65b5ee712",
    ),
    (
        "xls",
        "control",
        "cb5100bb73800aebd65b5f8005359b4e77cc7322304ecaab2d0329c9a804a898",
    ),
    (
        "xls",
        "dimensions-whole-grid",
        "94b3db5e4ae4a1b47d582140ce08840d6c37e1423bb786765102c77ec4a5c288",
    ),
    (
        "xls",
        "repeated-long-shared-text",
        "c55972dd170c1b379930e61c0fa455acfa38b8e02a2f2cad5f772dc732de3bd0",
    ),
    (
        "orc",
        "empty-file-control",
        "7308c3d5e5d29a443a8abe8e13a895d17fee0d0142bd563bf9670446c7097460",
    ),
    (
        "orc",
        "footer-past-64-mib",
        "e0789e114bc5335180cee282d4cc418b9c50c32bc84f61874851d02b1d3f7776",
    ),
    (
        "orc",
        "stripes-past-the-count-limit",
        "e836807b379c49bd7f87417b5493598db1f920340257d7c19637683675d47727",
    ),
    (
        "orc",
        "types-past-the-budget",
        "2efd96c1a3cc3e5eb214a30b0ce1cc18c523c26550a3dd9f0e038faa71389c7c",
    ),
    (
        "orc",
        "stripe-past-the-budget",
        "fe90e0d10bd1c0383d04dbbfa2ae3adec8effe45adc92b81b3cf7c0288f832dd",
    ),
    (
        "arrow-ipc",
        "footer-length-lie",
        "b48b640a32891c654c0a61588c07015f98b27965b490e52b703f18031922e2da",
    ),
    (
        "arrow-ipc",
        "buffer-declaring-4-gib-decompressed",
        "8d6d5c7be1fb4791dfa88c88463b5f439c691e9bb3e14a824ccb2934e8a7bdca",
    ),
    (
        "arrow-ipc",
        "delta-of-a-trillion-entries",
        "f06cf34fbe5aadbf6ef97082b98d1c05c4c5dfae0abd2e636e8b36c74a686519",
    ),
    (
        "pdf",
        "control",
        "70b896ef551f4b076796baefe38778eb5ca7a6f6aab001bae386a09c4f503f9c",
    ),
    (
        "pdf",
        "pages-past-10000",
        "2a714517a1278006b5cb013e5028c5a5eb993becadc9e51eaaf4d879e4a0ac59",
    ),
    (
        "pdf",
        "stream-inflates-past-256-mib",
        "a037a14ae5a0af2d90912a03ba7b3ac10d73441c720b4c848f4ee8425e7b59f0",
    ),
    (
        "pdf",
        "content-past-200000-tokens",
        "386bc63cc1d871d7e7bf9b4725650e5c4b1624dbb8fbb7c8d8da14902e48462f",
    ),
    (
        "pdf",
        "object-stream-inflates-past-its-share",
        "24ad283aae8309e477e86c09fa56d0a949794b6749eb3ff7043748056988ba49",
    ),
    (
        "pdf",
        "object-stream-member-past-256-kib",
        "fa6d86d8bcb40f26decfa876c685e6dd59f72ecd9877523c2e13a32eb30a1721",
    ),
    (
        "gzip",
        "blank-lines-past-the-expansion-floor",
        "46c622032bfc04566b64a3a8bc95a850748409fa7daf0681d457bdcf47206f00",
    ),
    (
        "bzip2",
        "blank-lines-past-the-expansion-floor",
        "cbd6646119ba2ea9b29198e2cb950f71867d4ea6f633a9801aa0c46aa03b946d",
    ),
    (
        "xz",
        "dictionary-of-one-gib",
        "66c1dbdd6c185fbf55dfbc9f5dbfda81e17b80bb602fe7c8e71407e5e46b7088",
    ),
    (
        "webp",
        "decode-past-the-allocation-cap",
        "c08d5ddf2a43e7507a08d2cd9fde1db391534b0ce7b99f8f0361981194d108bf",
    ),
    (
        "bmp",
        "declared-two-billion-square",
        "68fcb4e9600dd5370728d269779ab787e198fbb5b3bbf390c444f7e92f6500c7",
    ),
    (
        "sqlite",
        "control",
        "36532e0fab8affb5024aa6f6d32ca08099ebe52dde9e3d64204a5c7e9f4df6ca",
    ),
    (
        "sqlite",
        "blob-declaring-100-mib",
        "16e3ea28ec9f77870744f3e972398bd8552710cbfd09cd2fd0dcd26fdef883a3",
    ),
];

#[test]
fn every_fixture_has_its_pinned_digest() {
    let mut mismatches = Vec::new();
    for case in CASES {
        let digest = crate::checksums::hex(&Sha256::digest((case.build)()));
        let pinned = DIGESTS
            .iter()
            .find(|(reader, name, _)| *reader == case.reader && *name == case.name);
        if pinned.map(|(_, _, digest)| *digest) != Some(digest.as_str()) {
            mismatches.push(format!(
                "(\"{}\", \"{}\", \"{digest}\"),",
                case.reader, case.name
            ));
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
    assert_eq!(DIGESTS.len(), CASES.len());
}

#[test]
fn a_detail_tag_joins_the_kind_in_the_outcome() {
    let report = r#"{"results":[{"errorKind":"needs-memory","errorFields":{"detailTag":"memory-requirement"}}]}"#;
    assert_eq!(
        outcome(&observed(report, false, 1, 1.0)),
        "needs-memory/memory-requirement"
    );
}

#[test]
fn flags_set_their_own_option_and_nothing_else() {
    let none = parse(&[]).unwrap();
    assert!(none.reader.is_none() && none.exe.is_none() && !none.verbose);
    let verbose = parse(&["--verbose".to_string()]).unwrap();
    assert!(verbose.verbose && verbose.reader.is_none());
    let all = parse(&[
        "--reader".to_string(),
        "csv".to_string(),
        "--exe".to_string(),
        "/x".to_string(),
    ])
    .unwrap();
    assert_eq!(all.reader.as_deref(), Some("csv"));
    assert_eq!(all.exe, Some(std::path::PathBuf::from("/x")));
    assert!(!all.verbose);
}

#[test]
fn a_run_of_zeros_becomes_one_match_per_258_bytes() {
    assert!(deflate_zeros(258).len() > 200);
    assert!(deflate_zeros(259).len() < 16);
    assert!(deflate_zeros(259 + 258).len() < 16);
}

#[test]
fn cut_output_fails_the_case() {
    let mut cut = observed("{}", true, 1, 1.0);
    cut.truncated = true;
    let problems = failures(&case(Expect::Converts), &cut);
    assert_eq!(problems.len(), 1);
    assert!(problems[0].contains("output cut at"), "{problems:?}");
}

#[test]
fn the_scratch_folder_is_made_inside_an_existing_folder_only() {
    let base = tempfile::tempdir().unwrap();
    let made = scratch_dir(base.path()).unwrap();
    assert!(made.is_dir() && made.starts_with(base.path()));
    let again = scratch_dir(base.path()).unwrap_err();
    assert!(
        again.contains("could not create") && again.contains("iqleb-hostile-"),
        "{again}"
    );
    let missing = base.path().join("absent").join("deeper");
    let refused = scratch_dir(&missing).unwrap_err();
    assert!(
        refused.contains(&missing.display().to_string()),
        "{refused}"
    );
    assert!(!missing.exists() && !base.path().join("absent").exists());
    let file = base.path().join("file");
    std::fs::write(&file, b"x").unwrap();
    assert!(scratch_dir(&file)
        .unwrap_err()
        .contains("not an existing folder"));
}

#[test]
fn the_kill_grace_is_thirty_seconds_and_is_added_to_the_bound_in_milliseconds() {
    assert_eq!(KILL_GRACE, std::time::Duration::from_secs(30));
    let mut hung = case(Expect::Converts);
    hung.max_ms = 300;
    assert_eq!(
        kill_after(&hung, KILL_GRACE),
        std::time::Duration::from_millis(30_300)
    );
    hung.max_ms = 5_000;
    let grace = std::time::Duration::from_secs(1);
    assert_eq!(
        kill_after(&hung, grace),
        std::time::Duration::from_millis(6_000)
    );
}

#[cfg(unix)]
fn plain_case(max_ms: u64, budget_mb: u64) -> Case {
    Case {
        build: || b"x".to_vec(),
        max_rss_mb: 4096,
        max_ms,
        budget_mb,
        ..case(Expect::Converts)
    }
}

#[cfg(unix)]
extern "C" {
    fn dup(fd: i32) -> i32;
    fn dup2(from: i32, to: i32) -> i32;
    fn close(fd: i32) -> i32;
}

#[cfg(unix)]
#[allow(unsafe_code)]
fn run_script(
    case: &Case,
    body: &str,
    grace: std::time::Duration,
) -> (Result<(), String>, String, f64) {
    use std::os::unix::io::AsRawFd;
    let dir = tempfile::tempdir().unwrap();
    let _serial = SPAWNING
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let exe = script_exe(dir.path(), body);
    let stdin_file = tempfile::tempfile().unwrap();
    let saved = unsafe { dup(0) };
    unsafe { dup2(stdin_file.as_raw_fd(), 0) };
    let mut out = Vec::new();
    let started = std::time::Instant::now();
    let result = replay(&[case], &exe, dir.path(), true, grace, &mut out);
    let secs = started.elapsed().as_secs_f64();
    unsafe {
        dup2(saved, 0);
        close(saved);
    }
    (result, String::from_utf8(out).unwrap(), secs)
}

#[cfg(unix)]
#[test]
fn a_hung_child_is_killed_by_replay_at_its_bound_plus_the_grace_it_was_given() {
    let hung = plain_case(200, 256);
    let (result, out, secs) = run_script(&hung, "exec sleep 60", std::time::Duration::from_secs(1));
    assert!(result.is_err());
    assert!(secs < 5.0, "{secs} s\n{out}");
    assert!(out.contains("signal-9"), "{out}");
    assert!(out.contains("ms over 200 ms"), "{out}");
}

#[cfg(unix)]
#[test]
fn replay_passes_the_arguments_the_budget_and_a_closed_stdin_to_the_child() {
    let probe = Case {
        to: "tsv",
        file: "in.csv",
        expect: Expect::Refuses("k"),
        ..plain_case(5_000, 77)
    };
    let body = r#"printf '{"results":[{"errorKind":"k","error":"args %s budget %s stdin %s","errorFields":{}}]}' "$*" "$IQLEB_MEMORY_BUDGET_MB" "$(readlink /proc/self/fd/0 || { [ -c /dev/stdin ] && echo /dev/null; })"; exit 1"#;
    let (result, out, _) = run_script(&probe, body, KILL_GRACE);
    assert_eq!(result, Ok(()), "{out}");
    assert!(out.contains("args convert "), "{out}");
    assert!(out.contains("in.csv --to tsv --output "), "{out}");
    assert!(
        out.contains("out.tsv --overwrite --json budget 77 stdin /dev/null"),
        "{out}"
    );
}

#[cfg(unix)]
#[test]
fn a_case_page_is_passed_to_the_child_between_the_target_and_the_output() {
    let probe = Case {
        to: "png",
        file: "in.gif",
        page: "1000",
        expect: Expect::Refuses("k"),
        ..plain_case(5_000, 77)
    };
    let body = r#"printf '{"results":[{"errorKind":"k","error":"args %s","errorFields":{}}]}' "$*"; exit 1"#;
    let (result, out, _) = run_script(&probe, body, KILL_GRACE);
    assert_eq!(result, Ok(()), "{out}");
    assert!(
        out.contains("in.gif --to png --page 1000 --output "),
        "{out}"
    );
}

#[test]
fn json_records_are_an_array_or_one_line_each() {
    assert_eq!(
        json_records(2, 3, false),
        br#"[{"a":"xxx"},{"a":"xxx"}]"#.to_vec()
    );
    assert_eq!(
        json_records(2, 3, true),
        b"{\"a\":\"xxx\"}\n{\"a\":\"xxx\"}\n".to_vec()
    );
}

#[test]
fn mixed_lines_start_with_a_nested_and_a_plain_value_of_one_column() {
    let lines = jsonl_mixed_records(1, 3);
    assert_eq!(
        lines,
        b"{\"a\":{\"k\":1}}\n{\"a\":\"x\"}\n{\"a\":\"xxx\"}\n".to_vec()
    );
}

#[test]
fn wide_keys_are_distinct_zero_padded_names_in_one_record() {
    assert_eq!(
        json_wide_keys(3, 4),
        br#"[{"0000":1,"0001":1,"0002":1}]"#.to_vec()
    );
    let wide = json_wide_keys(4_000, 300);
    assert!(wide.len() > 4_000 * 300 && wide.len() < 4_000 * 310);
}

#[test]
fn an_avro_snappy_block_carries_only_the_declared_length_and_a_stub() {
    let bytes = avro_snappy_declared_length(300);
    let end = bytes.len() - 16;
    assert!(bytes.windows(6).any(|window| window == b"snappy"));
    assert_eq!(&bytes[end - 10..end], [2, 16, 0xac, 2, 0, 0, 0, 0, 0, 0]);
}

#[test]
fn an_avro_oversized_value_follows_the_requested_number_of_empty_values() {
    let bytes = avro_oversized_value_after(2, 5);
    let end = bytes.len() - 16;
    assert_eq!(&bytes[end - 5..end], [6, 6, 0, 0, 10]);
}

#[test]
fn avro_nested_items_repeat_the_item_in_every_inner_block() {
    let bytes = avro_nested_items(r#"{"type":"map","values":"null"}"#, &[7], 1, 2, 3);
    let end = bytes.len() - 16;
    assert_eq!(&bytes[end - 12..end], [4, 6, 7, 7, 7, 0, 6, 7, 7, 7, 0, 0]);
}

#[test]
fn a_repeated_json_key_closes_the_wrapper_the_record_or_the_nested_object() {
    assert_eq!(
        json_wrapper_repeated_key(2),
        br#"{"0":1,"1":1,"0":1}"#.to_vec()
    );
    assert_eq!(
        json_record_repeated_key(2),
        br#"[{"0":1,"1":1,"0":1}]"#.to_vec()
    );
    assert_eq!(
        json_nested_repeated_key(2),
        br#"[{"a":{"0":1,"1":1,"0":1}}]"#.to_vec()
    );
}

#[test]
fn csv_fixtures_have_the_requested_line_and_name_lengths() {
    assert_eq!(csv_long_line(3), b"a,b\n1,xxx\n".to_vec());
    assert_eq!(csv_wide_names(2, 3), b"nnn0,nnn1\n".to_vec());
}

#[test]
fn parquet_fixtures_are_framed_and_grow_with_the_requested_size() {
    for file in [parquet_zstd_page(1 << 20, 100), parquet_wide_header(10)] {
        assert_eq!(&file[..4], b"PAR1");
        assert_eq!(&file[file.len() - 4..], b"PAR1");
    }
    assert!(
        parquet_zstd_page(1 << 20, 20_000).len() > parquet_zstd_page(1 << 20, 100).len() + 19_000
    );
    assert!(parquet_wide_header(1_000).len() > parquet_wide_header(10).len() + 900);
}

#[test]
fn a_gif_of_tiny_frames_has_one_descriptor_per_frame_on_the_canvas() {
    let bytes = gif_frames(1000, 3);
    assert_eq!(&bytes[..6], b"GIF89a");
    assert_eq!(&bytes[6..10], [0xe8, 3, 0xe8, 3]);
    assert_eq!(bytes.len(), 6 + 4 + 9 + 3 * 15 + 1);
    assert_eq!(bytes.iter().filter(|&&byte| byte == 0x2c).count(), 3);
}

#[test]
fn an_orc_file_ends_with_its_postscript_and_the_postscript_length() {
    let bytes = super::columnar::orc(Some(70 << 20), 0);
    let length = usize::from(*bytes.last().unwrap());
    let postscript = &bytes[bytes.len() - 1 - length..bytes.len() - 1];
    assert!(bytes.starts_with(b"ORC"));
    assert!(postscript.ends_with(b"\x03ORC"));
    assert_eq!(postscript[0], 0x08);
}

#[test]
fn an_orc_footer_repeats_empty_stripes_and_types() {
    let after_magic = |bytes: Vec<u8>| bytes[3..7].to_vec();
    assert_eq!(
        after_magic(super::columnar::orc_empty_stripes(2)),
        [0x1a, 0, 0x1a, 0]
    );
    assert_eq!(
        after_magic(super::columnar::orc_types(2)),
        [0x22, 0, 0x22, 0]
    );
}

#[test]
fn an_orc_stripe_holds_the_bytes_its_footer_declares() {
    let bytes = super::columnar::orc_stripe(5);
    assert_eq!(bytes[3..8], [0; 5]);
    assert_eq!(bytes[8..14], [0x08, 3, 0x10, 8, 0x1a, 10]);
    assert_eq!(bytes[14..24], [0x08, 3, 0x10, 0, 0x18, 5, 0x20, 0, 0x28, 3]);
}

#[test]
fn an_arrow_file_ends_every_part_on_eight_bytes_and_keeps_the_declared_sizes() {
    for (bytes, declared) in [
        (super::columnar::arrow_compressed(4 << 30), 4i64 << 30),
        (super::columnar::arrow_delta(1 << 40), 1 << 40),
    ] {
        let end = bytes.len() - 10;
        let footer = u32::from_le_bytes(bytes[end..end + 4].try_into().unwrap()) as usize;
        assert_eq!((footer % 8, end % 8), (0, 0));
        assert_eq!(
            bytes[end - footer - 8..end - footer],
            [0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0]
        );
        assert!(bytes.as_chunks().0.contains(&declared.to_le_bytes()));
    }
}

#[test]
fn an_arrow_file_declares_its_footer_length_before_the_closing_magic() {
    let bytes = super::columnar::arrow_footer_lie(i32::MAX);
    assert!(bytes.starts_with(b"ARROW1\0\0") && bytes.ends_with(b"ARROW1"));
    assert_eq!(
        &bytes[bytes.len() - 10..bytes.len() - 6],
        &i32::MAX.to_le_bytes()
    );
}

#[test]
fn an_xls_file_is_a_compound_file_of_whole_sectors_holding_a_workbook() {
    let bytes = super::sheets::xls(0, 65_535, 255, &[(0, 0)]);
    assert_eq!(
        &bytes[..8],
        &[0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1]
    );
    assert_eq!(bytes.len() % 512, 0);
    assert_eq!(bytes.len(), 512 * (3 + 8));
}

#[test]
fn a_pdf_cross_reference_table_points_at_each_object() {
    let bytes = super::documents::pdf_text_pages(2);
    let text = String::from_utf8_lossy(&bytes).into_owned();
    let table = text.find("xref\n").unwrap();
    for (index, line) in text[table..].lines().skip(3).take(7).enumerate() {
        let offset: usize = line[..10].parse().unwrap();
        assert!(
            text[offset..].starts_with(&format!("{} 0 obj", index + 1)),
            "{line}"
        );
    }
}

fn count(bytes: &[u8], needle: &[u8]) -> usize {
    bytes
        .windows(needle.len())
        .filter(|window| *window == needle)
        .count()
}

#[test]
fn an_xls_shared_text_is_stored_once_and_split_over_continue_records() {
    let bytes = super::sheets::xls_shared_text(20_000, 5);
    assert_eq!(bytes.iter().filter(|byte| **byte == b'a').count(), 20_000);
    assert_eq!(count(&bytes, &[0x3c, 0x00, 0x41, 0x1f, 0x00, b'a']), 1);
    assert_eq!(count(&bytes, &[0x3c, 0x00, 0xa1, 0x0f, 0x00, b'a']), 1);
    assert_eq!(count(&bytes, &[0xfd, 0x00, 0x0a, 0x00]), 5);
}

#[test]
fn a_row_of_shared_text_stores_the_text_once_under_distinct_column_names() {
    let bytes = super::archives::xlsx_shared_text_in_one_row(1_000, 3);
    assert_eq!(count(&bytes, &[b'a'; 1_000]), 1);
    assert_eq!(count(&bytes, br#"<c t="s"><v>0</v></c>"#), 3);
    assert_eq!(
        count(&bytes, b"<c><v>0</v></c><c><v>1</v></c><c><v>2</v></c>"),
        1
    );
}

#[test]
fn a_padded_table_stores_one_wide_row_and_narrow_ones() {
    let bytes = super::archives::docx_padded_table(5, 3);
    let text = String::from_utf8_lossy(&bytes);
    assert_eq!(text.matches("<w:tr>").count(), 3);
    assert_eq!(text.matches("<w:tc>").count(), 5 + 2);
}

#[test]
fn an_object_stream_holds_one_member_of_the_requested_size() {
    let bytes = super::documents::pdf_object_stream_member(20);
    let text = String::from_utf8_lossy(&bytes);
    let member = format!("9 0 ({})", "a".repeat(20));
    assert!(text.contains(&format!(
        "/Type /ObjStm /N 1 /First 4 /Length {} >>\nstream\n{member}\nendstream",
        member.len()
    )));
}

#[test]
fn an_ods_content_part_reaches_the_requested_size() {
    let bytes = super::sheets::ods_content_past(1 << 20);
    assert!(bytes.windows(11).any(|window| window == b"content.xml"));
    assert!(bytes.len() > 1 << 20);
}

#[test]
fn a_gzip_of_blank_lines_declares_its_size_and_is_far_smaller_than_it() {
    let bytes = super::archives::gzip_blank_lines(1000);
    assert_eq!(&bytes[..3], [0x1f, 0x8b, 8]);
    assert_eq!(
        &bytes[bytes.len() - 4..],
        &(1 + 258 * 1000u32).to_le_bytes()
    );
    assert!(bytes.len() < 500);
}

#[test]
fn a_bzip2_of_blank_lines_holds_one_small_block_per_requested_block() {
    let one = super::archives::bzip2_blank_lines(1);
    let two = super::archives::bzip2_blank_lines(2);
    assert!(one.starts_with(b"BZh9\x31\x41\x59\x26\x53\x59"));
    assert!(two.len() < 2 * one.len() && two.len() < 100);
}

#[test]
fn an_xz_file_declares_the_requested_dictionary_in_its_block_header() {
    let bytes = super::archives::xz_declaring_dictionary(36);
    assert!(bytes.starts_with(b"\xfd7zXZ\0") && bytes.ends_with(b"YZ"));
    assert_eq!(&bytes[12..17], [2, 0, 0x21, 1, 36]);
    assert_eq!(bytes.len() % 4, 0);
}

#[test]
fn image_headers_carry_the_requested_dimensions() {
    let bmp = super::archives::bmp(7, 9);
    assert_eq!(&bmp[18..26], [7, 0, 0, 0, 9, 0, 0, 0]);
    let webp = super::archives::webp_lossless(16_383, 2);
    assert_eq!(&webp[8..16], b"WEBPVP8L");
    let packed = u32::from_le_bytes(webp[21..25].try_into().unwrap());
    assert_eq!((packed & 0x3fff, packed >> 14 & 0x3fff), (16_382, 1));
}

#[test]
fn a_sqlite_file_is_two_pages_and_spills_only_a_large_blob() {
    let small = super::columnar::sqlite_blob_declaring(8);
    let large = super::columnar::sqlite_blob_declaring(100 << 20);
    assert!(small.starts_with(b"SQLite format 3\0"));
    assert_eq!((small.len(), large.len()), (1024, 1024));
    assert_eq!(&large[large.len() - 4..], 3u32.to_be_bytes());
    assert_ne!(&small[small.len() - 4..], 3u32.to_be_bytes());
}
