use std::fs;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use crate::common::stderr;

const MANIFEST: &str = r#"[package]
name = "planted-fuzz"
version = "0.0.0"
edition = "2021"
publish = false

[package.metadata]
cargo-fuzz = true

[dependencies]
libfuzzer-sys = "0.4"

[workspace]

[[bin]]
name = "planted_panic"
path = "fuzz_targets/planted_panic.rs"
test = false
doc = false
bench = false

[[bin]]
name = "planted_allocation"
path = "fuzz_targets/planted_allocation.rs"
test = false
doc = false
bench = false

[[bin]]
name = "planted_clean"
path = "fuzz_targets/planted_clean.rs"
test = false
doc = false
bench = false
"#;

const PANIC: &str = "#![no_main]\nuse libfuzzer_sys::fuzz_target;\nfuzz_target!(|data: &[u8]| { if data.first() == Some(&b'P') { panic!(\"planted\"); } });\n";
const ALLOCATION: &str = "#![no_main]\nuse libfuzzer_sys::fuzz_target;\nfuzz_target!(|data: &[u8]| { if data.first() == Some(&b'A') { let mut v = vec![1u8; 512 << 20]; v[data.len()] = 2; std::hint::black_box(&v); } });\n";
const CLEAN: &str = "#![no_main]\nuse libfuzzer_sys::fuzz_target;\nfuzz_target!(|data: &[u8]| { std::hint::black_box(data.len()); });\n";

fn nightly_cargo(args: &[&str]) -> Command {
    let mut command = Command::new("cargo");
    command
        .args(args)
        .env("RUSTUP_TOOLCHAIN", "nightly")
        .env("RUSTUP_AUTO_INSTALL", "0")
        .stdin(Stdio::null());
    command
}

fn tools_available() -> Result<(), String> {
    let works = |args: &[&str]| {
        nightly_cargo(args)
            .output()
            .is_ok_and(|o| o.status.success())
    };
    if !works(&["--version"]) {
        return Err("the nightly toolchain is not installed".into());
    }
    if !works(&["fuzz", "--version"]) {
        return Err("cargo-fuzz is not installed".into());
    }
    Ok(())
}

fn planted_crate(root: &Path) {
    let targets = root.join("fuzz_targets");
    fs::create_dir_all(&targets).unwrap();
    fs::write(root.join("Cargo.toml"), MANIFEST).unwrap();
    for (name, body) in [
        ("planted_panic", PANIC),
        ("planted_allocation", ALLOCATION),
        ("planted_clean", CLEAN),
    ] {
        fs::write(targets.join(format!("{name}.rs")), body).unwrap();
        let corpus = root.join("corpus").join(name);
        fs::create_dir_all(&corpus).unwrap();
        fs::write(corpus.join("seed"), b"seed").unwrap();
    }
    fs::write(root.join("corpus/planted_panic/seed"), b"P").unwrap();
    fs::write(root.join("corpus/planted_allocation/seed"), b"A").unwrap();
}

fn files_under(dir: &Path) -> usize {
    fs::read_dir(dir)
        .into_iter()
        .flatten()
        .map(|entry| {
            let path = entry.unwrap().path();
            if path.is_dir() {
                files_under(&path)
            } else {
                1
            }
        })
        .sum()
}

fn run(root: &Path, artifacts: &Path, target: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_xtask"))
        .args([
            "fuzz-smoke",
            "--per-target-seconds",
            "5",
            "--rss-mb",
            "256",
            "--seeds",
            "fixtures",
        ])
        .arg("--targets")
        .arg(target)
        .arg("--fuzz-dir")
        .arg(root)
        .arg("--artifacts")
        .arg(artifacts)
        .env("CARGO_MANIFEST_DIR", env!("CARGO_MANIFEST_DIR"))
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

#[test]
fn the_toolchain_probe_never_lets_rustup_install_a_toolchain() {
    let probe = nightly_cargo(&["--version"]);
    let auto_install = probe
        .get_envs()
        .find(|(key, _)| *key == "RUSTUP_AUTO_INSTALL")
        .and_then(|(_, value)| value);
    assert_eq!(auto_install, Some("0".as_ref()));
}

#[test]
#[cfg_attr(
    windows,
    ignore = "on Windows needs the sanitizer runtime folder on PATH; run with --ignored once it is"
)]
fn real_libfuzzer_finds_a_planted_panic_and_a_planted_allocation_and_passes_a_clean_target() {
    if let Err(reason) = tools_available() {
        eprintln!("skipped: {reason}");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("fuzz");
    let artifacts = dir.path().join("artifacts");
    planted_crate(&root);

    let panic = run(&root, &artifacts, "planted_panic");
    let printed = String::from_utf8_lossy(&panic.stdout).into_owned();
    assert_eq!(
        panic.status.code(),
        Some(1),
        "{printed}{}",
        String::from_utf8_lossy(&panic.stderr)
    );
    assert!(
        printed.contains("crashes 1 (panic)"),
        "{printed}{}",
        stderr(&panic)
    );
    assert_eq!(files_under(&root.join("artifacts")), 0);
    if cfg!(windows) {
        eprintln!(
            "skipped the crash-file assertion for the panic: on Windows a Rust panic ends the \
             target before libFuzzer can save its input"
        );
        assert!(stderr(&panic).contains("1 of them left no input file"));
        assert_eq!(files_under(&artifacts), 0);
    } else {
        assert!(files_under(&artifacts) > 0);
    }

    let allocation = run(&root, &artifacts, "planted_allocation");
    let printed = String::from_utf8_lossy(&allocation.stdout).into_owned();
    assert_eq!(
        allocation.status.code(),
        Some(1),
        "{printed}{}",
        String::from_utf8_lossy(&allocation.stderr)
    );
    assert!(printed.contains("crashes 1 (oom)"), "{printed}");
    if cfg!(windows) {
        assert!(files_under(&artifacts.join("planted_allocation")) > 0);
        assert!(!stderr(&allocation).contains("left no input file"));
    }

    let clean = run(&root, &artifacts, "planted_clean");
    let printed = String::from_utf8_lossy(&clean.stdout).into_owned();
    assert!(
        clean.status.success(),
        "{printed}{}",
        String::from_utf8_lossy(&clean.stderr)
    );
    assert!(printed.contains("crashes 0"), "{printed}");
}

fn a_target_runs_five_seconds_without_a_crash(target: &str) {
    if let Err(reason) = tools_available() {
        eprintln!("skipped: {reason}");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .args([
            "fuzz-smoke",
            "--per-target-seconds",
            "5",
            "--targets",
            target,
        ])
        .arg("--artifacts")
        .arg(dir.path())
        .env("CARGO_MANIFEST_DIR", env!("CARGO_MANIFEST_DIR"))
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let printed = String::from_utf8_lossy(&output.stdout).into_owned();
    assert!(
        output.status.success(),
        "{printed}{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(printed.contains(&format!("{target}: 5s")), "{printed}");
    assert!(printed.contains("crashes 0"), "{printed}");
}

#[test]
#[cfg_attr(
    windows,
    ignore = "on Windows needs the sanitizer runtime folder on PATH; run with --ignored once it is"
)]
fn a_committed_target_runs_for_five_seconds_from_its_seeds() {
    a_target_runs_five_seconds_without_a_crash("detect_format");
}

#[test]
#[cfg_attr(
    windows,
    ignore = "on Windows needs the sanitizer runtime folder on PATH; run with --ignored once it is"
)]
fn svg_decode_runs_its_budget_from_the_committed_seeds_without_a_stack_overflow() {
    a_target_runs_five_seconds_without_a_crash("svg_decode");
}
