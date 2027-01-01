#![cfg(unix)]

use std::fs;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use crate::common::{stdout, write_executable};

const FAKE_CLI: &str = r##"#!/bin/sh
case "$FAKE_MODE" in
copy) cp "$2" "$6";;
refuse) cmp -s "$2" "$FAKE_ORIGINAL" || { printf '{"results":[{"status":"failed","errorKind":"damaged-file"}]}\n'; exit 1; }; cp "$2" "$6";;
same) printf 'a,b\n1,2\n' > "$6";;
unwritable)
  worker=$(getconf _NPROCESSORS_ONLN)
  while [ "$worker" -gt 0 ]; do
    worker=$((worker - 1))
    mkdir -p "$(dirname "$6")/worker-$worker/mutated.orc"
  done
  cp "$2" "$6";;
kind|nokind|panic|signal)
  if cmp -s "$2" "$FAKE_ORIGINAL"; then cp "$2" "$6"; exit 0; fi
  case "$FAKE_MODE" in
  kind) printf '{"results":[{"status":"failed","errorKind":"damaged-file"}]}\n'; exit 1;;
  nokind) printf '{"results":[{"status":"failed"}]}\n'; exit 1;;
  panic) exit 101;;
  signal) kill -9 $$;;
  esac;;
esac
"##;

const ORIGINAL: &[u8] = b"id,name\n1,alpha\n2,beta\n";

struct Harness {
    root: tempfile::TempDir,
}

impl Harness {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        write_executable(&root.path().join("fake-cli"), FAKE_CLI);
        fs::create_dir(root.path().join("fixtures")).unwrap();
        fs::write(root.path().join("fixtures/x.orc"), ORIGINAL).unwrap();
        fs::write(root.path().join("accepted.txt"), "# header\n").unwrap();
        Self { root }
    }

    fn path(&self, name: &str) -> std::path::PathBuf {
        self.root.path().join(name)
    }

    fn run(&self, mode: &str, extra: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_xtask"))
            .arg("damage-replay")
            .arg("--exe")
            .arg(self.path("fake-cli"))
            .arg("--fixtures")
            .arg(self.path("fixtures"))
            .arg("--accepted")
            .arg(self.path("accepted.txt"))
            .args(extra)
            .env("FAKE_MODE", mode)
            .env("FAKE_ORIGINAL", self.path("fixtures/x.orc"))
            .env("CARGO_MANIFEST_DIR", env!("CARGO_MANIFEST_DIR"))
            .stdin(Stdio::null())
            .output()
            .unwrap()
    }
}

fn line_with<'a>(text: &'a str, needle: &str) -> &'a str {
    text.lines()
        .find(|line| line.contains(needle))
        .unwrap_or_else(|| panic!("no line with '{needle}' in {text}"))
}

#[test]
fn the_same_seed_gives_the_same_offsets_and_digest() {
    let harness = Harness::new();
    let first = harness.run("refuse", &["--seed", "7", "--budget", "40"]);
    let second = harness.run("refuse", &["--seed", "7", "--budget", "40"]);
    let other = harness.run("refuse", &["--seed", "8", "--budget", "40"]);

    assert!(first.status.success(), "{}", stdout(&first));
    assert_eq!(stdout(&first), stdout(&second));
    assert_ne!(
        line_with(&stdout(&first), "digest plan"),
        line_with(&stdout(&other), "digest plan")
    );
}

#[test]
fn a_bit_flip_that_changes_the_csv_is_reported_and_fails() {
    let harness = Harness::new();
    let output = harness.run("copy", &["--seed", "1", "--budget", "5"]);
    let text = stdout(&output);

    assert!(!output.status.success());
    assert!(text.contains("VALUE CHANGE x.orc offset "), "{text}");
    assert!(line_with(&text, "VALUE CHANGE").contains(" bit "));
    assert!(text.contains("first differing row"), "{text}");
    assert!(text.contains("5 value change(s) at seed 1"), "{text}");
}

#[test]
fn a_refusal_or_identical_output_passes() {
    let harness = Harness::new();
    for mode in ["refuse", "same"] {
        let output = harness.run(mode, &["--seed", "3"]);
        let text = stdout(&output);

        assert!(output.status.success(), "{mode}: {text}");
        assert!(
            text.contains("0 value change(s) at seed 3"),
            "{mode}: {text}"
        );
    }
}

#[test]
fn the_budget_caps_the_mutations_per_file() {
    let harness = Harness::new();
    let output = harness.run("refuse", &["--budget", "9"]);

    assert!(stdout(&output).contains("fixtures 1 skipped 0 mutations 9"));
}

#[test]
fn an_accepted_offset_range_is_allowed() {
    let harness = Harness::new();
    let length = ORIGINAL.len() - 1;
    fs::write(
        harness.path("accepted.txt"),
        format!("x.orc 0-{length} flipped bit lies inside a text value\n"),
    )
    .unwrap();
    let output = harness.run("copy", &["--seed", "1", "--budget", "5"]);
    let text = stdout(&output);

    assert!(output.status.success(), "{text}");
    assert!(text.contains("allowed 5"), "{text}");
}

#[test]
fn an_accepted_entry_without_a_reason_is_refused() {
    let harness = Harness::new();
    fs::write(harness.path("accepted.txt"), "x.orc 0-3\n").unwrap();
    let output = harness.run("copy", &[]);

    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("accepted line 1"));
}

#[test]
fn a_file_whose_unmutated_conversion_fails_is_skipped() {
    let harness = Harness::new();
    fs::write(harness.path("fixtures/y.orc"), b"other bytes").unwrap();
    let output = harness.run("refuse", &["--budget", "4"]);

    assert!(stdout(&output).contains("fixtures 1 skipped 1 mutations 4"));
    assert!(Path::new(&harness.path("fixtures/y.orc")).exists());
}

#[test]
fn a_refusal_with_an_error_kind_is_refused_and_passes() {
    let harness = Harness::new();
    let output = harness.run("kind", &["--seed", "2", "--budget", "5"]);
    let text = stdout(&output);

    assert!(output.status.success(), "{text}");
    assert!(
        line_with(&text, "damage-replay orc:").contains("refused 5 "),
        "{text}"
    );
    assert!(
        line_with(&text, "damage-replay orc:").contains("failed 0 "),
        "{text}"
    );
    assert!(!text.contains("FAILED"), "{text}");
    assert!(!text.contains("failed at seed"), "{text}");
}

#[test]
fn an_exit_without_an_error_kind_a_panic_or_a_signal_is_failed() {
    let harness = Harness::new();
    for mode in ["nokind", "panic", "signal"] {
        let output = harness.run(mode, &["--seed", "2", "--budget", "5"]);
        let text = stdout(&output);

        assert!(!output.status.success(), "{mode}: {text}");
        assert!(
            line_with(&text, "damage-replay orc:").contains("failed 5 "),
            "{mode}: {text}"
        );
        assert!(
            line_with(&text, "damage-replay orc:").contains("refused 0 "),
            "{mode}: {text}"
        );
        assert!(!text.contains("VALUE CHANGE"), "{mode}: {text}");
        assert!(text.contains("5 failed at seed 2"), "{mode}: {text}");
        assert_eq!(
            text.matches("FAILED x.orc offset ").count(),
            5,
            "{mode}: {text}"
        );
        for line in text.lines().filter(|line| line.starts_with("FAILED ")) {
            let words: Vec<&str> = line.split(' ').collect();
            assert_eq!(words.len(), 6, "{line}");
            assert_eq!(words[4], "bit", "{line}");
        }
    }
}

#[test]
fn a_mutant_that_cannot_be_written_is_failed() {
    let harness = Harness::new();
    let output = harness.run("unwritable", &["--seed", "2", "--budget", "5"]);
    let text = stdout(&output);

    assert!(!output.status.success(), "{text}");
    assert!(
        line_with(&text, "damage-replay orc:").contains("refused 0 "),
        "{text}"
    );
    assert!(
        line_with(&text, "damage-replay orc:").contains("failed 5 "),
        "{text}"
    );
}

#[test]
fn the_verdict_digest_of_a_run_without_failed_mutants_is_the_refusal_digest() {
    let harness = Harness::new();
    let refused = harness.run("refuse", &["--seed", "4", "--budget", "9"]);
    let kinded = harness.run("kind", &["--seed", "4", "--budget", "9"]);
    let failed = harness.run("panic", &["--seed", "4", "--budget", "9"]);

    assert_eq!(
        line_with(&stdout(&refused), "digest plan"),
        line_with(&stdout(&kinded), "digest plan")
    );
    assert_ne!(
        line_with(&stdout(&refused), "digest plan"),
        line_with(&stdout(&failed), "digest plan")
    );
}

#[test]
fn every_baseline_converts_while_other_harnesses_start_in_parallel() {
    let skipped: Vec<String> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..16)
            .map(|_| {
                scope.spawn(|| {
                    (0..8)
                        .map(|_| stdout(&Harness::new().run("same", &["--budget", "1"])))
                        .filter(|text| !text.contains("fixtures 1 skipped 0"))
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        workers
            .into_iter()
            .flat_map(|worker| worker.join().unwrap())
            .collect()
    });

    assert!(skipped.is_empty(), "{skipped:?}");
}
