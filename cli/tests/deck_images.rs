use crate::common;

use common::{
    convert_in as run, iqleb, listing, run_publishing_when_staged, stderr_of, stdout_of,
    until_published_first, LATE_WRITER,
};
use std::path::{Path, PathBuf};
use std::process::Output;

const DECKS: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../core/tests/fixtures/deck-render/decks"
);
const HUGE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../core/tests/fixtures/deck-image/huge-slide.pptx"
);

fn staged(deck: &str, dir: &Path) -> PathBuf {
    let name = Path::new(deck).file_name().unwrap();
    let path = dir.join(name);
    std::fs::copy(deck, &path).unwrap();
    path
}

fn deck(name: &str, dir: &Path) -> PathBuf {
    staged(&format!("{DECKS}/{name}.pptx"), dir)
}

#[test]
fn page_all_writes_one_numbered_image_per_slide() {
    let dir = tempfile::tempdir().unwrap();
    deck("multi-slide", dir.path());
    let output = run(
        dir.path(),
        &["multi-slide.pptx", "--to", "png", "--page", "all"],
    );
    assert!(output.status.success(), "{}", stderr_of(&output));
    let names = listing(dir.path());
    let images: Vec<&String> = names.iter().filter(|name| name.ends_with(".png")).collect();
    assert!(images.len() > 1, "{names:?}");
    assert_eq!(images[0], "multi-slide-001.png");
    assert_eq!(images[1], "multi-slide-002.png");
    assert!(
        stdout_of(&output).contains("slides converted"),
        "{}",
        stdout_of(&output)
    );
    assert!(stderr_of(&output).contains("beta route: pptx to png"));
}

#[test]
fn page_all_writes_into_the_output_folder_and_skip_existing_keeps_what_is_there() {
    let dir = tempfile::tempdir().unwrap();
    deck("multi-slide", dir.path());
    let out = dir.path().join("slides");
    let args = [
        "multi-slide.pptx",
        "--to",
        "jpg",
        "--page",
        "all",
        "--output-dir",
        "slides",
    ];
    assert!(run(dir.path(), &args).status.success());
    let names = listing(&out);
    assert!(
        names.contains(&"multi-slide-001.jpg".to_string()),
        "{names:?}"
    );
    let first = std::fs::read(out.join("multi-slide-001.jpg")).unwrap();
    std::fs::write(out.join("multi-slide-001.jpg"), b"keep").unwrap();
    let again = run(dir.path(), &[&args[..], &["--skip-existing"]].concat());
    assert!(again.status.success());
    assert!(stdout_of(&again).contains("skipped: already exists"));
    assert_eq!(
        std::fs::read(out.join("multi-slide-001.jpg")).unwrap(),
        b"keep"
    );
    assert_ne!(first, b"keep");
}

#[test]
fn a_single_page_keeps_the_plain_output_name() {
    let dir = tempfile::tempdir().unwrap();
    deck("multi-slide", dir.path());
    let output = run(
        dir.path(),
        &["multi-slide.pptx", "--to", "png", "--page", "1"],
    );
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert!(dir.path().join("multi-slide.png").exists());
}

#[test]
fn without_a_page_the_first_slide_is_written_and_the_notes_say_so() {
    let dir = tempfile::tempdir().unwrap();
    deck("multi-slide", dir.path());
    let output = run(dir.path(), &["multi-slide.pptx", "--to", "png"]);
    assert!(output.status.success());
    let stderr = stderr_of(&output);
    assert!(
        stderr.contains("converted the first. Another slide can be chosen by number (--page N for one of them or --page all"),
        "{stderr}"
    );
    assert!(!stderr.contains("Gradient fills"), "{stderr}");
    assert!(!stderr.contains("tab stops"), "{stderr}");
}

#[test]
fn the_resolution_option_sets_the_image_size() {
    let dir = tempfile::tempdir().unwrap();
    deck("small-slide", dir.path());
    let output = run(
        dir.path(),
        &["small-slide.pptx", "--to", "png", "--dpi", "48"],
    );
    assert!(output.status.success(), "{}", stderr_of(&output));
    let image = image::open(dir.path().join("small-slide.png")).unwrap();
    assert_eq!((image.width(), image.height()), (480, 270));
}

#[test]
fn a_resolution_outside_the_range_is_refused_at_the_command_line() {
    let dir = tempfile::tempdir().unwrap();
    deck("small-slide", dir.path());
    for dpi in ["35", "601", "abc"] {
        let output = run(
            dir.path(),
            &["small-slide.pptx", "--to", "png", "--dpi", dpi],
        );
        assert_eq!(output.status.code(), Some(2), "{dpi}");
        assert!(stderr_of(&output).contains("--dpi must be a whole number from 36 to 600"));
    }
    assert!(!dir.path().join("small-slide.png").exists());
}

#[test]
fn a_resolution_is_refused_for_input_that_is_not_a_deck() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.csv"), "a,b\n1,2\n").unwrap();
    let output = run(dir.path(), &["a.csv", "--dpi", "96"]);
    assert!(!output.status.success());
    assert!(stderr_of(&output).contains("applies only to a presentation converted to images"));
}

#[test]
fn a_deck_over_the_pixel_ceiling_refuses_before_any_file_is_written() {
    let dir = tempfile::tempdir().unwrap();
    staged(HUGE, dir.path());
    for args in [
        &["huge-slide.pptx", "--to", "png", "--page", "all"][..],
        &["huge-slide.pptx", "--to", "png"][..],
    ] {
        let output = run(dir.path(), args);
        assert!(!output.status.success());
        assert!(
            stderr_of(&output).contains("16384"),
            "{}",
            stderr_of(&output)
        );
        assert_eq!(listing(dir.path()), ["huge-slide.pptx"]);
    }
}

#[test]
fn a_dry_run_lists_every_numbered_slide_image_and_writes_none() {
    let dir = tempfile::tempdir().unwrap();
    deck("multi-slide", dir.path());
    let output = run(
        dir.path(),
        &[
            "multi-slide.pptx",
            "--to",
            "png",
            "--page",
            "all",
            "--dry-run",
        ],
    );
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert!(stdout_of(&output).contains("multi-slide-001.png"));
    assert!(stdout_of(&output).contains("multi-slide-002.png"));
    assert_eq!(listing(dir.path()), ["multi-slide.pptx"]);
}

#[test]
fn a_selector_on_a_deck_is_no_longer_refused_as_an_unsupported_input() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.csv"), "a,b\n1,2\n").unwrap();
    let output = run(dir.path(), &["a.csv", "--page", "all"]);
    assert!(stderr_of(&output).contains("presentation files (.pptx, .ppsx, .potx"));
}

fn blocked_second_slide(dir: &Path, extra: &[&str]) -> Output {
    deck("multi-slide", dir);
    std::fs::create_dir(dir.join("multi-slide-002.png")).unwrap();
    let args = [
        &["multi-slide.pptx", "--to", "png", "--page", "all"][..],
        extra,
    ]
    .concat();
    run(dir, &args)
}

#[test]
fn a_failed_slide_removes_the_images_written_by_the_run_and_keeps_older_files() {
    let dir = tempfile::tempdir().unwrap();
    let output = blocked_second_slide(dir.path(), &[]);
    assert!(!output.status.success());
    assert!(
        stderr_of(&output).contains("--keep-partial"),
        "{}",
        stderr_of(&output)
    );
    assert_eq!(
        listing(dir.path()),
        ["multi-slide-002.png", "multi-slide.pptx"]
    );
    assert!(dir.path().join("multi-slide-002.png").is_dir());
}

#[test]
fn keep_partial_keeps_the_images_already_written_when_a_slide_fails() {
    let dir = tempfile::tempdir().unwrap();
    let output = blocked_second_slide(dir.path(), &["--keep-partial"]);
    assert!(!output.status.success());
    let names = listing(dir.path());
    assert!(
        names.contains(&"multi-slide-001.png".to_string()),
        "{names:?}"
    );
    assert!(dir.path().join("multi-slide-002.png").is_dir());
}

#[test]
fn a_macro_enabled_spelling_is_refused_by_name_and_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    for extension in ["pptm", "ppsm", "potm"] {
        let name = format!("macro.{extension}");
        std::fs::copy(format!("{DECKS}/small-slide.pptx"), dir.path().join(&name)).unwrap();
        for page in [&[][..], &["--page", "all"][..]] {
            let output = run(
                dir.path(),
                &[&[name.as_str(), "--to", "png"][..], page].concat(),
            );
            assert!(!output.status.success());
            let stderr = stderr_of(&output);
            assert!(stderr.contains("active-content"), "{stderr}");
            assert!(stderr.contains(extension), "{stderr}");
        }
    }
    assert!(listing(dir.path())
        .iter()
        .all(|name| !name.ends_with(".png")));
}

#[test]
fn a_failed_deck_does_not_remove_the_single_slide_images_of_another_deck() {
    let dir = tempfile::tempdir().unwrap();
    deck("small-slide", dir.path());
    std::fs::copy(
        format!("{DECKS}/small-slide.pptx"),
        dir.path().join("macro.pptm"),
    )
    .unwrap();
    let output = run(
        dir.path(),
        &["small-slide.pptx", "macro.pptm", "--to", "png"],
    );
    assert!(!output.status.success());
    assert!(dir.path().join("small-slide.png").exists());
}

fn existing_second_slide(extra: &[&str]) -> (tempfile::TempDir, Output) {
    let dir = tempfile::tempdir().unwrap();
    deck("multi-slide", dir.path());
    deck("small-slide", dir.path());
    std::fs::write(dir.path().join("multi-slide-002.png"), b"keep").unwrap();
    let args = [
        &["multi-slide.pptx", "small-slide.pptx"][..],
        &["--to", "png", "--page", "all"],
        extra,
    ]
    .concat();
    let output = run(dir.path(), &args);
    assert_eq!(output.status.code(), Some(1), "{}", stderr_of(&output));
    assert_eq!(
        std::fs::read(dir.path().join("multi-slide-002.png")).unwrap(),
        b"keep"
    );
    (dir, output)
}

fn error_kinds(output: &Output) -> Vec<(String, serde_json::Value)> {
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    report["results"]
        .as_array()
        .unwrap()
        .iter()
        .map(|result| {
            let status = result["status"].as_str().unwrap().to_string();
            (status, result["errorKind"].clone())
        })
        .collect()
}

#[test]
fn an_existing_slide_image_stops_its_whole_set_and_no_other_deck() {
    let (dir, output) = existing_second_slide(&[]);
    let stderr = stderr_of(&output);
    assert!(stderr.contains("multi-slide-002.png"), "{stderr}");
    assert!(stderr.contains("--overwrite"), "{stderr}");
    assert!(stderr.contains("--keep-partial"), "{stderr}");
    assert!(!stderr.contains("Removed"), "{stderr}");
    assert_eq!(
        listing(dir.path()),
        [
            "multi-slide-002.png",
            "multi-slide.pptx",
            "small-slide-001.png",
            "small-slide.pptx"
        ]
    );

    let (_dir, output) = existing_second_slide(&["--json"]);
    let kinds = error_kinds(&output);
    assert_eq!(kinds[0].0, "failed");
    assert!(kinds[0].1.is_null(), "{kinds:?}");
    assert_eq!(kinds[1], ("failed".into(), "output-exists".into()));
    assert_eq!(kinds.last().unwrap().0, "converted");
}

#[test]
fn keep_partial_writes_the_slides_whose_names_are_free() {
    let (dir, output) = existing_second_slide(&["--keep-partial", "--json"]);
    let kinds = error_kinds(&output);
    assert_eq!(kinds[0].0, "converted");
    assert_eq!(kinds[1], ("failed".into(), "output-exists".into()));
    assert!(dir.path().join("multi-slide-001.png").is_file());
}

#[test]
fn a_dry_run_of_a_set_with_an_existing_slide_image_agrees_with_the_run() {
    for extra in [&[][..], &["--keep-partial"]] {
        let (_dir, output) = existing_second_slide(&[extra, &["--json"]].concat());
        let real: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        let (_dir, output) = existing_second_slide(&[extra, &["--json", "--dry-run"]].concat());
        let plan: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        let planned = plan["results"].as_array().unwrap();
        let done = real["results"].as_array().unwrap();
        assert_eq!(planned.len(), done.len());
        for (planned, done) in planned.iter().zip(done) {
            assert_eq!(planned["error"], done["error"], "{extra:?}");
        }
    }
}

#[cfg(unix)]
#[test]
fn a_link_in_a_set_with_an_existing_slide_image_keeps_its_own_refusal() {
    let dir = tempfile::tempdir().unwrap();
    deck("multi-slide", dir.path());
    std::fs::write(dir.path().join("multi-slide-001.png"), b"keep").unwrap();
    std::os::unix::fs::symlink("nowhere", dir.path().join("multi-slide-002.png")).unwrap();
    let args = ["multi-slide.pptx", "--to", "png", "--page", "all", "--json"];
    let output = run(dir.path(), &args);
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(
        report["results"][1]["errorFields"]["detailTag"], "output-not-regular-file",
        "{report}"
    );
}

#[test]
fn overwrite_replaces_an_existing_slide_image() {
    let dir = tempfile::tempdir().unwrap();
    deck("multi-slide", dir.path());
    std::fs::write(dir.path().join("multi-slide-002.png"), b"old").unwrap();
    let args = ["multi-slide.pptx", "--to", "png", "--page", "all"];
    let output = run(
        dir.path(),
        &[&args[..], &["--overwrite", "--json"]].concat(),
    );
    assert!(output.status.success(), "{}", stderr_of(&output));
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert!(report["results"][0].get("replaced").is_none(), "{report}");
    assert_eq!(report["results"][1]["replaced"], true, "{report}");
}

#[test]
fn a_slide_image_that_appears_during_the_run_is_kept_and_the_set_is_removed() {
    let (dir, output) = until_published_first(|| {
        let dir = tempfile::tempdir().unwrap();
        deck("multi-slide", dir.path());
        let mut command = iqleb();
        command.current_dir(dir.path()).args([
            "convert",
            "multi-slide.pptx",
            "--to",
            "png",
            "--page",
            "all",
            "--jobs",
            "1",
            "--json",
        ]);
        let destination = dir.path().join("multi-slide-002.png");
        run_publishing_when_staged(command, b"", dir.path(), &destination)
            .map(|output| (dir, output))
    });
    assert_eq!(output.status.code(), Some(1), "{}", stderr_of(&output));
    assert_eq!(
        error_kinds(&output)[1],
        ("failed".into(), "output-exists".into())
    );
    assert_eq!(
        listing(dir.path()),
        ["multi-slide-002.png", "multi-slide.pptx"]
    );
    assert_eq!(
        std::fs::read(dir.path().join("multi-slide-002.png")).unwrap(),
        LATE_WRITER
    );
}
