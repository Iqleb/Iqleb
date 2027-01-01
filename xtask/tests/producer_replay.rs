#![cfg(unix)]

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};

use crate::common::{stdout, write_executable};

use serde_json::{json, Value};

const FAKE_PYTHON: &str = r##"#!/bin/sh
[ -n "$FAKE_GENERATION_FAILS" ] && { echo "no such producer" >&2; exit 1; }
while [ $# -gt 0 ]; do [ "$1" = "--out" ] && out="$2"; shift; done
mkdir -p "$out"
for name in $FAKE_FILES; do
  case "$name" in "$IQLEB_PRODUCERS"*) ;; *) [ -n "$IQLEB_PRODUCERS" ] && continue;; esac
  case "$name" in
    *.values.csv) printf "${FAKE_VALUES:-a,b\n1,2\n}" > "$out/$name" ;;
    *) printf 'a,b\n1,2\n' > "$out/$name" ;;
  esac
done
echo "corpus producers seed 1 count 1000 digest feedbeef"
"##;

const FAKE_CLI: &str = r##"#!/bin/sh
[ -n "$FAKE_CRASH" ] && exit 3
if [ -n "$FAKE_REFUSE" ] && echo "$2" | grep -q "$FAKE_REFUSE"; then
  printf '{"errorKind":"needs-memory","errorFields":{"detailTag":"memory-requirement"}}'
  exit 1
fi
cp "$2" "$6"
"##;

struct Harness {
    root: tempfile::TempDir,
}

impl Harness {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        for (name, body) in [("fake-python", FAKE_PYTHON), ("fake-cli", FAKE_CLI)] {
            write_executable(&root.path().join(name), body);
        }
        let harness = Self { root };
        harness.expect(&[pair("alpha-ods-small", "alpha", "ods", Value::Null)]);
        harness
    }

    fn path(&self, name: &str) -> PathBuf {
        self.root.path().join(name)
    }

    fn expect(&self, pairs: &[(String, Value)]) {
        let entries: serde_json::Map<String, Value> = pairs.iter().cloned().collect();
        let document = json!({"seed": 1, "pairs": entries});
        fs::write(self.path("expected.json"), document.to_string()).unwrap();
    }

    fn run(&self, files: &str, extra: &[&str], env: &[(&str, &str)]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_xtask"))
            .arg("producer-replay")
            .arg("--exe")
            .arg(self.path("fake-cli"))
            .arg("--python")
            .arg(self.path("fake-python"))
            .arg("--expected")
            .arg(self.path("expected.json"))
            .args(extra)
            .env("FAKE_FILES", files)
            .envs(env.iter().copied())
            .env("CARGO_MANIFEST_DIR", env!("CARGO_MANIFEST_DIR"))
            .stdin(Stdio::null())
            .output()
            .unwrap()
    }
}

fn pair(name: &str, producer: &str, format: &str, tweak: Value) -> (String, Value) {
    let mut entry = json!({
        "producer": producer,
        "format": format,
        "size": "small",
        "to": ["csv"],
        "expect": "converts",
    });
    if let Value::Object(extra) = tweak {
        entry.as_object_mut().unwrap().extend(extra);
    }
    (name.to_string(), entry)
}

fn line_with<'a>(text: &'a str, needle: &str) -> &'a str {
    text.lines()
        .find(|line| line.contains(needle))
        .unwrap_or_else(|| panic!("no line with '{needle}' in {text}"))
}

#[test]
fn a_converting_pair_passes_and_the_table_names_producer_format_size_and_rss() {
    let harness = Harness::new();
    let output = harness.run("alpha-ods-small.ods", &[], &[]);
    let text = stdout(&output);
    let row = line_with(&text, "alpha");

    assert!(output.status.success(), "{text}");
    assert!(row.contains("ods") && row.contains("small") && row.contains("csv"));
    assert!(row.contains("converts") && row.ends_with("PASS"), "{row}");
    assert!(text.contains("seed 1 corpus producers seed 1 count 1000 digest feedbeef"));
    assert!(text.contains("1 passed, 0 failed, 0 known refusals, 0 skipped"));
}

#[test]
fn a_refused_file_that_is_expected_to_convert_fails_with_its_outcome() {
    let harness = Harness::new();
    let output = harness.run(
        "alpha-ods-small.ods",
        &[],
        &[("FAKE_REFUSE", "alpha-ods-small")],
    );
    let text = stdout(&output);

    assert!(!output.status.success());
    assert!(line_with(&text, "alpha").contains("FAIL refused: needs-memory/memory-requirement"));
    assert!(text.contains("0 passed, 1 failed"));
}

#[test]
fn a_known_refusal_passes_and_a_refusal_that_converts_now_fails() {
    let harness = Harness::new();
    harness.expect(&[pair(
        "alpha-ods-small",
        "alpha",
        "ods",
        json!({"expect": "refused", "issue": 12}),
    )]);
    let refused = harness.run(
        "alpha-ods-small.ods",
        &[],
        &[("FAKE_REFUSE", "alpha-ods-small")],
    );
    let fixed = harness.run("alpha-ods-small.ods", &[], &[]);

    assert!(refused.status.success(), "{}", stdout(&refused));
    assert!(line_with(&stdout(&refused), "alpha").ends_with("KNOWN REFUSAL #12"));
    assert!(!fixed.status.success());
    assert!(line_with(&stdout(&fixed), "alpha").contains("now converts"));
}

#[test]
fn a_refusal_that_ends_without_a_typed_error_is_a_crash_and_fails() {
    let harness = Harness::new();
    harness.expect(&[pair(
        "alpha-ods-small",
        "alpha",
        "ods",
        json!({"expect": "refused", "issue": 12}),
    )]);
    let output = harness.run("alpha-ods-small.ods", &[], &[("FAKE_CRASH", "1")]);

    assert!(!output.status.success());
    assert!(line_with(&stdout(&output), "alpha").contains("FAIL crashed: failed-without-kind"));
}

#[test]
fn a_producer_that_is_not_installed_is_skipped_and_fails_only_under_require_all() {
    let harness = Harness::new();
    let lenient = harness.run("", &[], &[]);
    let strict = harness.run("", &["--require-all"], &[]);

    assert!(lenient.status.success(), "{}", stdout(&lenient));
    assert!(line_with(&stdout(&lenient), "alpha").ends_with("SKIPPED (not installed)"));
    assert!(stdout(&lenient).contains("0 passed, 0 failed, 0 known refusals, 1 skipped"));
    assert!(!strict.status.success());
}

#[test]
fn a_peak_rss_over_the_pair_budget_fails() {
    let harness = Harness::new();
    harness.expect(&[pair(
        "alpha-ods-small",
        "alpha",
        "ods",
        json!({"max_rss_mb": 0}),
    )]);
    let output = harness.run("alpha-ods-small.ods", &[], &[]);

    assert!(!output.status.success());
    assert!(line_with(&stdout(&output), "alpha").contains("peak RSS"));
}

#[test]
fn a_generated_file_missing_from_the_expected_file_fails() {
    let harness = Harness::new();
    let output = harness.run("alpha-ods-small.ods beta-pdf-small.pdf", &[], &[]);
    let text = stdout(&output);

    assert!(!output.status.success());
    assert!(line_with(&text, "beta-pdf-small.pdf").contains("not listed in the expected file"));
}

#[test]
fn the_producer_flag_runs_one_producer_and_passes_it_to_the_generator() {
    let harness = Harness::new();
    harness.expect(&[
        pair("alpha-ods-small", "alpha", "ods", Value::Null),
        pair("beta-pdf-small", "beta", "pdf", Value::Null),
    ]);
    let output = harness.run(
        "alpha-ods-small.ods beta-pdf-small.pdf",
        &["--producer", "beta"],
        &[],
    );
    let text = stdout(&output);

    assert!(output.status.success(), "{text}");
    assert!(!text.contains("alpha"), "{text}");
    assert!(line_with(&text, "beta").ends_with("PASS"));
}

#[test]
fn an_unknown_producer_or_a_failing_generator_is_an_error() {
    let harness = Harness::new();
    let unknown = harness.run("", &["--producer", "gamma"], &[]);
    let broken = harness.run("", &[], &[("FAKE_GENERATION_FAILS", "1")]);

    assert!(String::from_utf8_lossy(&unknown.stderr).contains("no pair for producer 'gamma'"));
    assert!(String::from_utf8_lossy(&broken.stderr).contains("no such producer"));
    assert!(!unknown.status.success() && !broken.status.success());
}

#[test]
fn a_refused_pair_without_an_issue_number_is_rejected() {
    let harness = Harness::new();
    harness.expect(&[pair(
        "alpha-ods-small",
        "alpha",
        "ods",
        json!({"expect": "refused"}),
    )]);
    let output = harness.run("alpha-ods-small.ods", &[], &[]);

    assert!(String::from_utf8_lossy(&output.stderr).contains("needs the 'issue' number"));
    assert!(!output.status.success());
}

fn with_values(harness: &Harness, rules: Value) {
    let (name, entry) = pair("alpha-ods-small", "alpha", "ods", json!({"values": true}));
    let mut document = json!({"seed": 1, "pairs": {}, "cell_rules": {"alpha": rules}});
    document["pairs"][name] = entry;
    fs::write(harness.path("expected.json"), document.to_string()).unwrap();
}

const BOTH: &str = "alpha-ods-small.ods alpha-ods-small.values.csv";

#[test]
fn cells_equal_to_the_generated_values_pass() {
    let harness = Harness::new();
    with_values(&harness, json!([]));
    let output = harness.run(BOTH, &[], &[]);

    assert!(output.status.success(), "{}", stdout(&output));
}

#[test]
fn a_changed_missing_or_extra_cell_fails_and_names_producer_format_and_cell() {
    for (values, expected) in [
        ("a,b\\n1,3\\n", "alpha ods cell B2 changed: '3' became '2'"),
        ("a,b\\n1,2,9\\n", "alpha ods cell C2 missing: '9'"),
        ("a,b\\n1\\n", "alpha ods cell B2 extra: '2'"),
        ("a,b\\n1,2\\n4\\n", "alpha ods cell A3 missing: '4'"),
    ] {
        let harness = Harness::new();
        with_values(&harness, json!([]));
        let output = harness.run(BOTH, &[], &[("FAKE_VALUES", values)]);
        let text = stdout(&output);

        assert!(!output.status.success(), "{text}");
        assert!(line_with(&text, "FAIL").contains(expected), "{text}");
    }
}

#[test]
fn a_listed_rule_with_a_reason_accepts_the_difference_it_describes() {
    let harness = Harness::new();
    let values = [("FAKE_VALUES", "a,b\\n1,2.000\\n")];
    with_values(&harness, json!([]));
    let without = harness.run(BOTH, &[], &values);
    with_values(
        &harness,
        json!([{"rule": "number-by-value", "reason": "the producer stores a number"}]),
    );
    let with = harness.run(BOTH, &[], &values);
    with_values(&harness, json!([{"rule": "number-by-value"}]));
    let unexplained = harness.run(BOTH, &[], &values);

    assert!(!without.status.success(), "{}", stdout(&without));
    assert!(with.status.success(), "{}", stdout(&with));
    assert!(String::from_utf8_lossy(&unexplained.stderr).contains("needs a 'reason'"));
}

#[test]
fn a_pair_that_should_have_values_and_has_none_fails() {
    let harness = Harness::new();
    with_values(&harness, json!([]));
    let output = harness.run("alpha-ods-small.ods", &[], &[]);

    assert!(!output.status.success());
    assert!(stdout(&output).contains("no generated values"));
}
