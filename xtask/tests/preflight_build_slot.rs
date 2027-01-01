use std::io::{BufRead, BufReader, Read};
use std::path::Path;
use std::process::{Child, Command, Stdio};

use crate::common::git::git;
use crate::common::{preflight_steps, write_executable};

const SUMMARY: &str = "=== fast development-check summary";

fn checkout() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let scripts = dir.path().join("scripts");
    std::fs::create_dir(&scripts).unwrap();
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../scripts/watch-command.mjs");
    std::fs::copy(source, scripts.join("watch-command.mjs")).unwrap();
    write_executable(
        &dir.path().join("cargo"),
        format!(
            "#!/bin/sh\necho started by cargo: $1\nshift\nexec '{}' \"$@\"\n",
            env!("CARGO_BIN_EXE_xtask")
        ),
    );
    git(dir.path(), &["init", "-q", "-b", "main"]);
    git(dir.path(), &["add", "."]);
    git(dir.path(), &["commit", "-q", "-m", "seed"]);
    dir
}

struct Started(Child);

impl Drop for Started {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn started(checkout: &Path, program: &str, args: &[&str], held: Option<&str>) -> Started {
    let mut command = Command::new(program);
    command
        .current_dir(checkout)
        .args(args)
        .env("CARGO", checkout.join("cargo"))
        .env("CARGO_MANIFEST_DIR", checkout.join("xtask"))
        .env("CARGO_TARGET_DIR", checkout.join("target"))
        .env("IQLEB_PREFLIGHT_MIN_FREE_GIB", "0")
        .env("IQLEB_HEAVY_LOCK", checkout.join("slot"))
        .env("IQLEB_RUN_LEDGER", "")
        .env_remove("IQLEB_STAGED_INDEX")
        .env_remove("IQLEB_HEAVY_HELD")
        .env_remove("IQLEB_WATCH_WAITS")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(held) = held {
        command.env("IQLEB_HEAVY_HELD", held);
    }
    Started(command.spawn().unwrap())
}

fn preflight(checkout: &Path, held: Option<&str>, run: &[&str]) -> Started {
    let steps = preflight_steps("FAST_STEPS");
    let mut args = vec!["preflight", "--profile", "fast"];
    for step in steps.iter().filter(|step| !run.contains(&step.as_str())) {
        args.extend(["--skip", step]);
    }
    started(checkout, env!("CARGO_BIN_EXE_xtask"), &args, held)
}

fn finished(mut run: Started) -> (Option<i32>, String, String) {
    let errors = run.0.stderr.take();
    let reader = std::thread::spawn(move || text(errors));
    let output = text(run.0.stdout.take());
    (run.0.wait().unwrap().code(), output, reader.join().unwrap())
}

fn text(source: Option<impl Read>) -> String {
    let mut text = String::new();
    if let Some(mut source) = source {
        source.read_to_string(&mut text).unwrap();
    }
    text
}

fn line_with(lines: &mut impl BufRead, wanted: &str) -> String {
    let mut line = String::new();
    while !line.contains(wanted) {
        line.clear();
        assert_ne!(lines.read_line(&mut line).unwrap(), 0, "no {wanted}");
    }
    line
}

#[test]
fn a_direct_preflight_waits_for_the_owner_of_the_build_slot_and_names_it() {
    let dir = checkout();
    let release = dir.path().join("release");
    let wait = "const fs = require('fs'); const t = setInterval(() => { if (fs.existsSync('release')) clearInterval(t); }, 20); setTimeout(() => process.exit(1), 120000).unref();";
    let script = "scripts/watch-command.mjs";
    let mut owner = started(
        dir.path(),
        "node",
        &[
            script,
            "--hold",
            "--name",
            "other-build",
            "--",
            "node",
            "-e",
            wait,
        ],
        None,
    );
    line_with(
        &mut BufReader::new(owner.0.stderr.take().unwrap()),
        "\"acquire\"",
    );

    let mut waiting = preflight(dir.path(), None, &[]);
    let mut errors = BufReader::new(waiting.0.stderr.take().unwrap());
    let line = line_with(&mut errors, "\"wait\"");
    assert!(line.contains("other-build"), "{line}");
    assert!(waiting.0.try_wait().unwrap().is_none());

    std::fs::write(release, "").unwrap();
    assert!(owner.0.wait().unwrap().success());
    line_with(&mut errors, "\"acquire\"");
    let rest = text(Some(errors));
    let (_, output, _) = finished(waiting);
    assert!(
        output.starts_with("started by cargo: xtask\n"),
        "{output}\n{rest}"
    );
    assert_eq!(output.matches(SUMMARY).count(), 1, "{output}\n{rest}");
    assert!(!dir.path().join("slot").exists());
}

#[test]
fn a_preflight_inside_a_hold_does_not_take_the_slot_again() {
    let dir = checkout();
    let (_, output, errors) = finished(preflight(dir.path(), Some("1 now"), &[]));
    assert!(!errors.contains("\"acquire\""), "{errors}");
    assert!(!output.contains("started by cargo"), "{output}");
    assert_eq!(output.matches(SUMMARY).count(), 1, "{output}");
}

#[test]
fn a_failed_step_fails_the_direct_preflight_too() {
    let dir = checkout();
    for held in [None, Some("1 now")] {
        let (code, output, errors) = finished(preflight(dir.path(), held, &["conflict-markers"]));
        assert!(
            output.contains("FAIL  conflict-markers"),
            "{output}\n{errors}"
        );
        assert_eq!(code, Some(1), "{output}\n{errors}");
    }
}
