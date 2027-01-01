use crate::common::{core_fixture, run_on_two, stderr_of, stdout_of, write_file};
use serde_json::Value;

fn damaged_mp3(dir: &std::path::Path) -> std::path::PathBuf {
    let bytes = std::fs::read(core_fixture("mp3/cbr_stereo.mp3")).unwrap();
    let mut at = bytes
        .windows(2)
        .position(|pair| pair == [0xFF, 0xFB])
        .unwrap();
    for _ in 0..8 {
        at += 144_000 * 128 / 44_100 + usize::from(bytes[at + 2] >> 1 & 1);
    }
    let damaged = [
        &bytes[..at],
        &[0x00, 0xFF, 0x13, 0x77, 0x10][..],
        &bytes[at..],
    ]
    .concat();
    write_file(dir, "damaged.mp3", damaged)
}

#[test]
fn damaged_frames_print_a_note_line_and_a_json_note_with_the_count() {
    let dir = tempfile::tempdir().unwrap();
    let input = damaged_mp3(dir.path());
    let output = run_on_two(&["convert", "-o"], dir.path().join("out.wav"), &input);
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert!(
        stderr_of(&output).contains("note: 1 damaged frame of the source was skipped"),
        "{}",
        stderr_of(&output)
    );
    let json = run_on_two(
        &["convert", "--json", "-o"],
        dir.path().join("json.wav"),
        &input,
    );
    let report: Value = serde_json::from_str(stdout_of(&json).trim()).unwrap();
    let notes = report["results"][0]["notes"].as_array().unwrap();
    assert!(
        notes
            .iter()
            .any(|note| note.as_str().unwrap().contains("1 damaged frame")),
        "{report}"
    );
}

#[test]
fn fail_on_loss_refuses_damaged_frames_and_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let input = damaged_mp3(dir.path());
    let wav = dir.path().join("out.wav");
    let output = run_on_two(&["convert", "--fail-on-loss", "--json", "-o"], &wav, &input);
    assert!(!output.status.success());
    let report: Value = serde_json::from_str(stdout_of(&output).trim()).unwrap();
    let result = &report["results"][0];
    assert_eq!(result["errorKind"], "fidelity-loss", "{report}");
    assert_eq!(
        result["errorFields"]["kinds"], "audioFramesSkipped: 1",
        "{report}"
    );
    assert!(!wav.exists());
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
}
