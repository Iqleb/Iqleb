use crate::common::{run_args, run_in, stderr_of, write_file};
use serde_json::Value;

#[test]
fn an_input_only_an_addon_converts_is_refused_as_missing_addon() {
    let dir = tempfile::tempdir().unwrap();
    let remedy = if cfg!(target_os = "macos") {
        "Add-ons are not available on macOS."
    } else {
        "see 'iqleb addons'"
    };
    for (name, format) in [("photo.heic", "HEIC"), ("song.aac", "AAC")] {
        write_file(dir.path(), name, "x");
        let run = |args: &[&str]| run_in(dir.path(), args);
        let output = run(&["convert", name, "--json"]);
        assert_eq!(output.status.code(), Some(1));
        let summary: Value = serde_json::from_slice(&output.stdout).unwrap();
        let entry = &summary["results"][0];
        assert_eq!(entry["errorKind"], "missing-addon");
        assert_eq!(entry["errorFields"]["format"], format);
        assert_eq!(entry["errorFields"]["path"], name);
        for args in [&["convert", name][..], &["inspect", name]] {
            let output = run(args);
            assert_eq!(output.status.code(), Some(1));
            assert!(stderr_of(&output).contains(remedy));
        }
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
        std::fs::remove_file(dir.path().join(name)).unwrap();
    }
}

#[test]
fn formats_lists_the_routes_that_need_an_addon() {
    let output = run_args(&["formats"]);
    let text = String::from_utf8(output.stdout).unwrap();
    let (_, addons) = text
        .split_once("Needs an add-on that you install yourself (see 'iqleb addons'):\n")
        .expect("the section is there");
    assert!(addons.contains("  heic:          to png, jpg, bmp, tiff, webp\n"));
    assert!(addons.contains("  aac:           to wav, aiff, flac, mp3\n"));
    assert!(addons.contains("  wav:           to aac, mp3\n"));
}
