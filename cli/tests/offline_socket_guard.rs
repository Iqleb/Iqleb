#![cfg(target_os = "linux")]

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::common::{core_fixture, stderr_of, write_file};
use crate::images_support::{gradient, write_image};

const OPT_OUT: &str = "IQLEB_ALLOW_NO_STRACE";
const SKIP_NOTICE: &str = "SKIPPED, NOT A PASS: the offline socket guard did not run";

fn strace(dir: &Path, log: &Path, command: &mut Command) -> std::io::Result<std::process::Output> {
    let mut traced = Command::new("strace");
    traced
        .args([
            "-f",
            "-qq",
            "-e",
            "trace=%network",
            "-e",
            "signal=none",
            "-o",
        ])
        .arg(log)
        .arg("--")
        .arg(command.get_program())
        .args(command.get_args())
        .current_dir(dir)
        .stdin(Stdio::null());
    traced.output()
}

fn tracer_unavailable(dir: &Path) -> Option<String> {
    let log = dir.join("canary.trace");
    let mut canary = Command::new("bash");
    canary.args(["-c", "exec 3<>/dev/tcp/127.0.0.1/9"]);
    match strace(dir, &log, &mut canary) {
        Err(error) => Some(format!("strace cannot be started: {error}")),
        Ok(output) => {
            let seen = std::fs::read_to_string(&log).unwrap_or_default();
            (!seen.contains("socket(")).then(|| {
                format!(
                    "strace recorded no socket call from a bash canary; strace said: {}",
                    String::from_utf8_lossy(&output.stderr).trim()
                )
            })
        }
    }
}

pub(crate) fn strace_is_missing(dir: &Path, name: &str) -> bool {
    let Some(reason) = tracer_unavailable(dir) else {
        return false;
    };
    assert!(
        std::env::var_os(OPT_OUT).is_some_and(|value| value == "1"),
        "the offline socket guard cannot run ({name}): {reason}; install strace and allow ptrace, or set {OPT_OUT}=1 to skip it knowingly (docs/security/offline-socket-guard.md)"
    );
    eprintln!("{SKIP_NOTICE} ({name}): {reason}");
    true
}

fn staged(dir: &Path, fixtures: &[&str]) -> PathBuf {
    let root = core_fixture("");
    let staged: Vec<PathBuf> = fixtures
        .iter()
        .map(|fixture| {
            let path = dir.join(Path::new(fixture).file_name().unwrap());
            std::fs::copy(root.join(fixture), &path).unwrap();
            path
        })
        .collect();
    staged[0].clone()
}

fn conversion_makes_no_network_call(
    name: &str,
    prepare: impl FnOnce(&Path) -> PathBuf,
    output_name: &str,
) {
    let dir = tempfile::tempdir().unwrap();
    if strace_is_missing(dir.path(), name) {
        return;
    }
    let input = prepare(dir.path());
    let log = dir.path().join("iqleb.trace");
    let mut convert = Command::new(env!("CARGO_BIN_EXE_iqleb"));
    convert
        .args(["convert", "-o", output_name])
        .arg(input.file_name().unwrap());
    let output = strace(dir.path(), &log, &mut convert).unwrap();
    assert!(output.status.success(), "{}", stderr_of(&output));
    let written = std::fs::metadata(dir.path().join(output_name)).unwrap();
    assert!(written.len() > 0, "empty output written");
    let seen = std::fs::read_to_string(&log).unwrap();
    assert!(
        seen.is_empty(),
        "{name} conversion attempted network calls:\n{seen}"
    );
}

#[test]
fn a_tabular_conversion_attempts_no_network_call() {
    conversion_makes_no_network_call(
        "tabular",
        |dir| write_file(dir, "table.csv", "id,name\n1,a\n2,b\n"),
        "table.json",
    );
}

#[test]
fn a_document_conversion_attempts_no_network_call() {
    conversion_makes_no_network_call(
        "document",
        |dir| write_file(dir, "note.md", "# Title\n\nbody text\n"),
        "note.docx",
    );
}

#[test]
fn an_image_conversion_attempts_no_network_call() {
    conversion_makes_no_network_call(
        "image",
        |dir| write_image(dir, "picture.png", &gradient(16, 16)),
        "picture.jpg",
    );
}

#[test]
fn an_archive_conversion_attempts_no_network_call() {
    conversion_makes_no_network_call(
        "archive",
        |dir| crate::archive_routes::tar_with(dir, "bundle.tar", &[("a.txt", b"alpha")]),
        "bundle.zip",
    );
}

#[test]
fn an_audio_conversion_attempts_no_network_call() {
    conversion_makes_no_network_call(
        "audio",
        |dir| crate::audio_routes::pcm_wav(dir, "song.wav"),
        "song.flac",
    );
}

#[test]
fn a_video_conversion_attempts_no_network_call() {
    conversion_makes_no_network_call(
        "video",
        |dir| staged(dir, &["video/mp4-h264-aac.mp4"]),
        "clip.mkv",
    );
}

#[test]
fn a_presentation_conversion_attempts_no_network_call() {
    conversion_makes_no_network_call(
        "presentation",
        |dir| staged(dir, &["deck-render/decks/small-slide.pptx"]),
        "deck.pdf",
    );
}

#[test]
fn a_subtitle_conversion_attempts_no_network_call() {
    conversion_makes_no_network_call(
        "subtitle",
        |dir| staged(dir, &["captions/basic.srt"]),
        "basic.vtt",
    );
}

#[test]
fn a_font_conversion_attempts_no_network_call() {
    conversion_makes_no_network_call(
        "font",
        |dir| staged(dir, &["fonts/latin.ttf"]),
        "latin.woff2",
    );
}

#[test]
fn a_model_conversion_with_its_material_library_attempts_no_network_call() {
    conversion_makes_no_network_call(
        "model",
        |dir| staged(dir, &["models/cube.obj", "models/cube.mtl"]),
        "cube.stl",
    );
}
