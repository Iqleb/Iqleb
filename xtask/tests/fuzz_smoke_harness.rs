#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use crate::common::write_executable;

const FAKE_CARGO: &str = r##"#!/bin/sh
[ "$1" = "--version" ] && exit 0
[ "$1" = "fuzz" ] || exit 2
shift
[ "$1" = "--version" ] && exit 0
mode="$1"
[ -n "$FAKE_ARGS" ] && echo "$RUSTUP_TOOLCHAIN $*" >> "$FAKE_ARGS"
for arg in "$@"; do
  case "$arg" in -artifact_prefix=*) prefix="${arg#-artifact_prefix=}";; esac
done
if [ "$mode" = "tmin" ]; then
  printf 'xxxxxx' > "${prefix}minimized-from-big"
  printf 'xxx' > "${prefix}minimized-from-mid"
  printf 'x' > "${prefix}minimized-from-small"
  exit 0
fi
if [ "$FAKE_OUTCOME" = broken ]; then
  echo "error: could not compile" >&2
  exit 101
fi
echo "INFO: Seed: 7" >&2
case "$FAKE_OUTCOME" in
  clean)
    echo "#9 DONE cov: 5 ft: 6 corp: 1/1b" >&2
    echo "stat::number_of_executed_units: 9" >&2
    exit 0;;
  panic)
    echo "thread panicked at somewhere" >&2
    echo secret-input > "${prefix}crash-1"
    exit 77;;
  nofile)
    echo "thread panicked at somewhere" >&2
    exit 77;;
  oom)
    echo "ERROR: libFuzzer: out-of-memory (malloc(1073741824))" >&2
    echo secret-input > "${prefix}oom-1"
    exit 71;;
esac
"##;

struct Harness {
    root: tempfile::TempDir,
}

impl Harness {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        write_executable(&root.path().join("fake-cargo"), FAKE_CARGO);
        let targets = root.path().join("fuzz/fuzz_targets");
        fs::create_dir_all(&targets).unwrap();
        fs::write(targets.join("avro_read.rs"), b"").unwrap();
        let corpus = root.path().join("fuzz/corpus/avro_read");
        fs::create_dir_all(&corpus).unwrap();
        fs::write(corpus.join("seed"), b"s").unwrap();
        Self { root }
    }

    fn artifacts(&self) -> PathBuf {
        self.root.path().join("artifacts")
    }

    fn run(&self, outcome: &str, extra: &[&str]) -> Output {
        self.run_into(&self.artifacts(), outcome, extra)
    }

    fn run_into(&self, artifacts: &Path, outcome: &str, extra: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_xtask"))
            .arg("fuzz-smoke")
            .args([
                "--per-target-seconds",
                "1",
                "--seeds",
                "fixtures",
                "--fuzz-dir",
            ])
            .arg(self.root.path().join("fuzz"))
            .arg("--artifacts")
            .arg(artifacts)
            .args(extra)
            .env("IQLEB_FUZZ_CARGO", self.root.path().join("fake-cargo"))
            .env("FAKE_OUTCOME", outcome)
            .env("CARGO_MANIFEST_DIR", env!("CARGO_MANIFEST_DIR"))
            .stdin(Stdio::null())
            .output()
            .unwrap()
    }
}

fn probe(cargo: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_xtask"))
        .args(["fuzz-smoke", "--minutes", "1"])
        .env("IQLEB_FUZZ_CARGO", cargo)
        .env("CARGO_MANIFEST_DIR", env!("CARGO_MANIFEST_DIR"))
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

fn text(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

#[test]
fn a_clean_run_exits_zero_and_prints_counts() {
    let harness = Harness::new();
    let output = harness.run("clean", &[]);
    assert!(output.status.success(), "{}", text(&output));
    let printed = text(&output);
    assert!(
        printed.contains("avro_read: 1s, 1 seeds, runs 9"),
        "{printed}"
    );
    assert!(printed.contains("crashes 0"), "{printed}");
}

#[test]
fn image_pdf_runs_from_the_committed_image_decode_seeds() {
    let harness = Harness::new();
    let fuzz = harness.root.path().join("fuzz");
    fs::write(fuzz.join("fuzz_targets/image_pdf.rs"), b"").unwrap();
    let images = fuzz.join("corpus/image_decode");
    fs::create_dir_all(&images).unwrap();
    fs::write(images.join("png"), b"p").unwrap();
    fs::write(images.join("gif"), b"g").unwrap();
    let output = harness.run("clean", &["--targets", "image_pdf"]);
    assert!(output.status.success(), "{}", text(&output));
    let printed = text(&output);
    assert!(printed.contains("image_pdf: 1s, 2 seeds"), "{printed}");
}

#[test]
fn nightly_limits_and_the_dictionary_reach_libfuzzer() {
    let harness = Harness::new();
    let log = harness.root.path().join("args.log");
    let output = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .args([
            "fuzz-smoke",
            "--per-target-seconds",
            "7",
            "--rss-mb",
            "321",
            "--timeout-secs",
            "9",
            "--fuzz-dir",
        ])
        .arg(harness.root.path().join("fuzz"))
        .arg("--artifacts")
        .arg(harness.artifacts())
        .env("IQLEB_FUZZ_CARGO", harness.root.path().join("fake-cargo"))
        .env("FAKE_OUTCOME", "clean")
        .env("FAKE_ARGS", &log)
        .env("CARGO_MANIFEST_DIR", env!("CARGO_MANIFEST_DIR"))
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", text(&output));
    let args = fs::read_to_string(&log).unwrap();
    assert!(args.starts_with("nightly run --fuzz-dir "), "{args}");
    for flag in [
        " avro_read ",
        "-max_total_time=7",
        "-rss_limit_mb=321",
        "-malloc_limit_mb=321",
        "-timeout=9",
        "-max_len=262144",
        "-print_final_stats=1",
        "-artifact_prefix=",
    ] {
        assert!(args.contains(flag), "{flag} missing from {args}");
    }
    assert!(!args.contains("-dict="), "{args}");
}

#[test]
fn a_planted_panic_fails_the_run_and_prints_only_its_class() {
    let harness = Harness::new();
    let output = harness.run("panic", &[]);
    let printed = text(&output);
    assert_eq!(output.status.code(), Some(1), "{printed}");
    assert!(printed.contains("crashes 1 (panic)"), "{printed}");
    assert!(
        !printed.contains("secret-input") && !printed.contains("somewhere"),
        "{printed}"
    );
    assert!(harness.artifacts().join("avro_read/crash-1").is_file());
    let kept: Vec<_> = fs::read_dir(harness.artifacts().join("avro_read"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .filter(|name| name.starts_with("minimized-from-"))
        .collect();
    assert_eq!(kept, ["minimized-from-small"]);
    assert!(!printed.contains("left no input file"), "{printed}");
}

#[test]
fn a_nonzero_exit_without_an_artifact_still_counts_as_a_crash() {
    let harness = Harness::new();
    let output = harness.run("nofile", &[]);
    let printed = text(&output);
    assert_eq!(output.status.code(), Some(1), "{printed}");
    assert!(printed.contains("crashes 1 (panic)"), "{printed}");
    assert!(
        printed.contains("1 of them left no input file"),
        "{printed}"
    );
}

#[test]
fn a_planted_allocation_over_the_limit_fails_as_oom() {
    let harness = Harness::new();
    let output = harness.run("oom", &["--rss-mb", "64"]);
    let printed = text(&output);
    assert_eq!(output.status.code(), Some(1), "{printed}");
    assert!(printed.contains("crashes 1 (oom)"), "{printed}");
    assert!(!printed.contains("1073741824"), "{printed}");
}

#[test]
fn a_build_failure_is_an_error_not_a_crash() {
    let harness = Harness::new();
    let output = harness.run("broken", &[]);
    let printed = text(&output);
    assert_eq!(output.status.code(), Some(1), "{printed}");
    assert!(
        printed.contains("could not build or start avro_read"),
        "{printed}"
    );
    assert!(printed.contains("error: could not compile"), "{printed}");
    assert!(!printed.contains("crashes"), "{printed}");
}

#[test]
fn artifacts_are_private_and_never_inside_the_repository() {
    let harness = Harness::new();
    let output = harness.run("clean", &[]);
    assert!(output.status.success(), "{}", text(&output));
    let mode = fs::metadata(harness.artifacts())
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o700);

    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let inside = repo.join("target").join("fuzz-smoke-artifacts-test");
    let refused = harness.run_into(&inside, "clean", &[]);
    let _ = fs::remove_dir_all(&inside);
    assert_eq!(refused.status.code(), Some(1));
    assert!(
        text(&refused).contains("inside the repository"),
        "{}",
        text(&refused)
    );
}

#[test]
fn missing_tools_print_the_install_lines() {
    let harness = Harness::new();
    let output = probe(&harness.root.path().join("does-not-exist"));
    let printed = text(&output);
    assert_eq!(output.status.code(), Some(1), "{printed}");
    assert!(
        printed.contains("rustup toolchain install nightly --profile minimal"),
        "{printed}"
    );
    assert!(
        printed.contains("cargo install cargo-fuzz --locked"),
        "{printed}"
    );
}

#[test]
fn a_tool_that_exits_nonzero_prints_only_its_install_line() {
    let harness = Harness::new();
    let without_fuzz = harness.root.path().join("cargo-without-fuzz");
    write_executable(
        &without_fuzz,
        "#!/bin/sh\n[ \"$1\" = \"--version\" ] && exit 0\nexit 1\n",
    );
    let output = probe(&without_fuzz);
    let printed = text(&output);
    assert_eq!(output.status.code(), Some(1), "{printed}");
    assert!(
        printed.contains("cargo install cargo-fuzz --locked"),
        "{printed}"
    );
    assert!(!printed.contains("rustup toolchain install"), "{printed}");
}

#[test]
fn a_tool_that_cannot_start_prints_its_os_error_not_install_lines() {
    let harness = Harness::new();
    let unstartable = harness.root.path().join("not-executable-cargo");
    write_executable(&unstartable, FAKE_CARGO);
    fs::set_permissions(&unstartable, fs::Permissions::from_mode(0o644)).unwrap();
    let output = probe(&unstartable);
    let printed = text(&output);
    assert_eq!(output.status.code(), Some(1), "{printed}");
    assert!(printed.contains("os error 13"), "{printed}");
    assert!(printed.contains("not-executable-cargo"), "{printed}");
    assert!(!printed.contains("rustup toolchain install"), "{printed}");
    assert!(!printed.contains("cargo install cargo-fuzz"), "{printed}");
}

#[test]
fn a_cargo_fuzz_probe_that_cannot_start_prints_its_os_error_not_install_lines() {
    let harness = Harness::new();
    let self_disabling = harness.root.path().join("self-disabling-cargo");
    write_executable(&self_disabling, "#!/bin/sh\nchmod 644 \"$0\"\nexit 0\n");
    let output = probe(&self_disabling);
    let printed = text(&output);
    assert_eq!(output.status.code(), Some(1), "{printed}");
    assert!(printed.contains("os error 13"), "{printed}");
    assert!(printed.contains("self-disabling-cargo"), "{printed}");
    assert!(!printed.contains("rustup toolchain install"), "{printed}");
    assert!(!printed.contains("cargo install cargo-fuzz"), "{printed}");
}

#[test]
fn a_refused_repository_directory_is_not_created() {
    let harness = Harness::new();
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let inside = repo
        .join("target")
        .join("fuzz-smoke-not-created")
        .join("deeper");
    let output = harness.run_into(&inside, "clean", &[]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        text(&output).contains("inside the repository"),
        "{}",
        text(&output)
    );
    assert!(!inside.exists());
    assert!(!repo.join("target").join("fuzz-smoke-not-created").exists());
}

#[test]
fn an_artifact_directory_with_missing_parents_is_created_private() {
    let harness = Harness::new();
    let nested = harness.root.path().join("a").join("b").join("artifacts");
    let output = harness.run_into(&nested, "clean", &[]);
    assert!(output.status.success(), "{}", text(&output));
    assert_eq!(
        fs::metadata(&nested).unwrap().permissions().mode() & 0o777,
        0o700
    );
}
