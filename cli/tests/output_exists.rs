use crate::common;

use crate::images_support::{flat, write_image};
use common::{
    big_csv, convert_in as run, iqleb, no_staging_file_remains, run_publishing_when_staged,
    stderr_of, stdout_of, until_published_first, write_file, LATE_WRITER,
};
use rusqlite::Connection;
use serde_json::Value;
use std::path::Path;
use std::process::Output;

const CSV: &str = "a,b\n1,x\n2,y\n";
const KEPT: &[u8] = b"unrelated bytes";

fn json(output: &Output) -> Value {
    serde_json::from_slice(&output.stdout)
        .unwrap_or_else(|error| panic!("{error}: {}", stdout_of(output)))
}

fn read(dir: &Path, name: &str) -> Vec<u8> {
    std::fs::read(dir.join(name)).unwrap()
}

fn assert_message(text: &str, name: &str) {
    for part in [
        name,
        "already exists",
        "--overwrite",
        "--skip-existing",
        "-o",
    ] {
        assert!(text.contains(part), "{part}: {text}");
    }
}

#[test]
fn every_way_to_name_one_output_refuses_an_existing_file() {
    let cases: &[(&[&str], &str)] = &[
        (&["a.csv"], "a.parquet"),
        (&["a.csv", "-o", "named.jsonl"], "named.jsonl"),
        (&["a.csv", "--output-dir", "out"], "out/a.parquet"),
        (&["a.png", "b.png", "--combine", "-o", "all.pdf"], "all.pdf"),
        (&["a.png", "--combine", "-o", "all.ico"], "all.ico"),
        (&["book.db", "--table", "one", "--to", "csv"], "book.csv"),
    ];
    for (args, name) in cases {
        let dir = inputs();
        write_file(dir.path(), name, KEPT);
        let output = run(dir.path(), args);
        assert_eq!(output.status.code(), Some(1), "{args:?}");
        assert_message(
            &stderr_of(&output),
            Path::new(name).file_name().unwrap().to_str().unwrap(),
        );
        assert_eq!(stdout_of(&output), "", "{args:?}");

        let report = json(&run(dir.path(), &[args, &["--json"][..]].concat()));
        assert_eq!(report["failed"], 1, "{report}");
        let result = &report["results"][0];
        assert_eq!(result["status"], "failed", "{report}");
        assert_eq!(result["errorKind"], "output-exists", "{report}");
        assert_eq!(result["errorFields"]["path"], result["output"], "{report}");
        assert!(result["output"]
            .as_str()
            .unwrap()
            .ends_with(Path::new(name).file_name().unwrap().to_str().unwrap()));
        assert_message(result["error"].as_str().unwrap(), "already exists");
        assert_eq!(read(dir.path(), name), KEPT, "{args:?}");
    }
}

#[test]
fn piped_input_refuses_an_existing_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_file(dir.path(), "out.jsonl", KEPT);
    let args = [
        "convert",
        "-",
        "--from",
        "csv",
        "-o",
        path.to_str().unwrap(),
    ];
    let output = common::run_with_stdin(&args, CSV);
    assert_eq!(output.status.code(), Some(1));
    assert_message(&stderr_of(&output), "out.jsonl");
    assert_eq!(std::fs::read(&path).unwrap(), KEPT);

    let output = common::run_with_stdin(&[&args[..], &["--overwrite"]].concat(), CSV);
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert!(stdout_of(&output).contains("replaced the existing file"));
    assert_ne!(std::fs::read(&path).unwrap(), KEPT);
}

#[test]
fn a_single_file_is_refused_before_it_is_converted() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "broken.parquet", "not a parquet file");
    write_file(dir.path(), "broken.csv", KEPT);
    let report = json(&run(
        dir.path(),
        &["broken.parquet", "--to", "csv", "--json"],
    ));
    assert_eq!(
        report["results"][0]["errorKind"], "output-exists",
        "{report}"
    );
}

#[test]
fn a_missing_input_is_reported_before_the_existing_output() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "out.jsonl", KEPT);
    let args = ["missing.csv", "-o", "out.jsonl"];
    let report = json(&run(dir.path(), &[&args[..], &["--json"]].concat()));
    assert_eq!(report["results"][0]["errorKind"], "io", "{report}");
    let plan = json(&run(
        dir.path(),
        &[&args[..], &["--dry-run", "--json"]].concat(),
    ));
    assert_eq!(plan["results"][0]["error"], report["results"][0]["error"]);
}

#[test]
fn an_output_over_its_input_is_reported_before_the_existing_output() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "a.csv", CSV);
    assert!(run(dir.path(), &["a.csv"]).status.success());
    let original = read(dir.path(), "a.parquet");
    for flags in [&[][..], &["--overwrite"]] {
        let args = ["a.parquet", "--to", "parquet", "-o", "a.parquet", "--json"];
        let report = json(&run(dir.path(), &[&args[..], flags].concat()));
        assert_eq!(
            report["results"][0]["errorKind"], "output-is-input",
            "{report}"
        );
        assert_eq!(read(dir.path(), "a.parquet"), original);
    }
}

#[test]
fn a_combined_input_named_as_the_output_is_reported_before_the_existing_output() {
    let dir = tempfile::tempdir().unwrap();
    write_image(dir.path(), "a.png", &flat(16, [10, 20, 30, 255]));
    write_file(dir.path(), "b.ico", KEPT);
    let args = ["a.png", "b.ico", "--combine", "-o", "b.ico"];
    let report = json(&run(dir.path(), &[&args[..], &["--json"]].concat()));
    assert_ne!(
        report["results"][0]["errorKind"], "output-exists",
        "{report}"
    );
    assert_eq!(read(dir.path(), "b.ico"), KEPT);
}

#[test]
fn a_folder_at_the_output_name_keeps_its_own_refusal() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "a.csv", CSV);
    std::fs::create_dir(dir.path().join("a.parquet")).unwrap();
    let report = json(&run(dir.path(), &["a.csv", "--json"]));
    assert_eq!(
        report["results"][0]["errorKind"], "write-failed",
        "{report}"
    );
    assert_eq!(
        report["results"][0]["errorFields"]["detailTag"],
        "output-not-regular-file"
    );
}

#[cfg(unix)]
#[test]
fn a_link_at_the_output_name_keeps_its_own_refusal() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "a.csv", CSV);
    write_file(dir.path(), "target", KEPT);
    for target in ["target", "nowhere"] {
        let link = dir.path().join("a.parquet");
        std::os::unix::fs::symlink(target, &link).unwrap();
        let report = json(&run(dir.path(), &["a.csv", "--json"]));
        assert_eq!(
            report["results"][0]["errorFields"]["detailTag"], "output-not-regular-file",
            "{report}"
        );
        std::fs::remove_file(link).unwrap();
    }
    assert_eq!(read(dir.path(), "target"), KEPT);
}

#[test]
fn a_batch_fails_only_the_files_that_collide() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["a.csv", "b.csv", "c.csv"] {
        write_file(dir.path(), name, CSV);
    }
    write_file(dir.path(), "b.parquet", KEPT);
    let output = run(dir.path(), &["a.csv", "b.csv", "c.csv"]);
    assert_eq!(output.status.code(), Some(1));
    let stderr = stderr_of(&output);
    assert_message(&stderr, "b.parquet");
    assert!(stderr.contains("1 of 3 conversions failed."), "{stderr}");
    for name in ["a.parquet", "c.parquet"] {
        assert!(dir.path().join(name).is_file(), "{name}");
        std::fs::remove_file(dir.path().join(name)).unwrap();
    }

    let output = run(dir.path(), &["a.csv", "b.csv", "c.csv", "--json"]);
    assert_eq!(output.status.code(), Some(1));
    let report = json(&output);
    assert_eq!(
        (&report["converted"], &report["failed"]),
        (&2.into(), &1.into())
    );
    assert_eq!(report["results"][1]["errorKind"], "output-exists");
    assert_eq!(report["results"][1]["output"], "b.parquet");
    assert_eq!(read(dir.path(), "b.parquet"), KEPT);
}

#[test]
fn a_mirrored_folder_fails_only_the_file_that_collides() {
    let dir = tempfile::tempdir().unwrap();
    for folder in ["src/one", "src/two", "out/two"] {
        std::fs::create_dir_all(dir.path().join(folder)).unwrap();
    }
    write_file(dir.path(), "src/one/a.csv", CSV);
    write_file(dir.path(), "src/two/a.csv", CSV);
    write_file(dir.path(), "out/two/a.parquet", KEPT);
    let output = run(
        dir.path(),
        &[
            "src/**/*.csv",
            "--source-root",
            "src",
            "--output-dir",
            "out",
            "--json",
        ],
    );
    assert_eq!(output.status.code(), Some(1));
    let report = json(&output);
    assert_eq!(
        (&report["converted"], &report["failed"]),
        (&1.into(), &1.into())
    );
    assert!(dir.path().join("out/one/a.parquet").is_file());
    assert_eq!(read(dir.path(), "out/two/a.parquet"), KEPT);
}

#[test]
fn two_inputs_with_one_output_name_still_stop_the_batch_at_the_start() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "a.csv", CSV);
    write_file(dir.path(), "a.tsv", "a\tb\n1\t2\n");
    write_file(dir.path(), "b.csv", CSV);
    write_file(dir.path(), "a.parquet", KEPT);
    let output = run(dir.path(), &["a.csv", "a.tsv", "b.csv"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr_of(&output).contains("would both write"),
        "{}",
        stderr_of(&output)
    );
    assert!(!dir.path().join("b.parquet").exists());
    assert_eq!(read(dir.path(), "a.parquet"), KEPT);
}

#[test]
fn one_input_with_several_outputs_fails_only_the_part_that_collides() {
    let dir = inputs();
    write_file(dir.path(), "book-one.csv", KEPT);
    let args = ["book.db", "--table", "all", "--to", "csv"];
    let output = run(dir.path(), &args);
    assert_eq!(output.status.code(), Some(1));
    assert_message(&stderr_of(&output), "book-one.csv");
    assert!(dir.path().join("book-two.csv").is_file());
    assert_eq!(read(dir.path(), "book-one.csv"), KEPT);

    let output = run(
        dir.path(),
        &[&args[..], &["--overwrite", "--json"]].concat(),
    );
    assert!(output.status.success(), "{}", stderr_of(&output));
    let report = json(&output);
    assert_eq!(report["results"][0]["replaced"], true, "{report}");
    assert_eq!(report["results"][1]["replaced"], true, "{report}");
}

#[test]
fn overwrite_says_which_files_were_replaced() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "a.csv", CSV);
    write_file(dir.path(), "b.csv", CSV);
    for inputs in [&["a.csv"][..], &["a.csv", "b.csv"]] {
        write_file(dir.path(), "a.parquet", KEPT);
        let _ = std::fs::remove_file(dir.path().join("b.parquet"));
        let report = json(&run(
            dir.path(),
            &[inputs, &["--overwrite", "--json"]].concat(),
        ));
        assert_eq!(report["results"][0]["replaced"], true, "{report}");
        assert!(report["results"][1].get("replaced").is_none(), "{report}");

        let _ = std::fs::remove_file(dir.path().join("b.parquet"));
        let output = run(dir.path(), &[inputs, &["--overwrite"]].concat());
        let stdout = stdout_of(&output);
        let said: Vec<&str> = stdout
            .lines()
            .filter(|line| line.contains("replaced the existing file"))
            .collect();
        assert_eq!(said.len(), 1, "{stdout}");
        assert!(said[0].starts_with("a.csv → a.parquet"), "{stdout}");
    }
    assert_ne!(read(dir.path(), "a.parquet"), KEPT);
}

#[test]
fn a_combined_output_replaced_with_overwrite_says_so() {
    let dir = inputs();
    write_file(dir.path(), "all.pdf", KEPT);
    let args = [
        "a.png",
        "b.png",
        "--combine",
        "-o",
        "all.pdf",
        "--overwrite",
    ];
    let output = run(dir.path(), &args);
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert!(stdout_of(&output).contains("replaced the existing file"));
    let report = json(&run(dir.path(), &[&args[..], &["--json"]].concat()));
    assert_eq!(report["results"][0]["replaced"], true, "{report}");
}

#[test]
fn skip_existing_neither_fails_nor_says_replaced() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "a.csv", CSV);
    write_file(dir.path(), "a.parquet", KEPT);
    let output = run(dir.path(), &["a.csv", "--skip-existing", "--json"]);
    assert_eq!(output.status.code(), Some(0));
    let report = json(&output);
    assert_eq!(report["results"][0]["status"], "skipped", "{report}");
    assert!(report["results"][0].get("replaced").is_none(), "{report}");
    assert!(report["results"][0].get("errorKind").is_none(), "{report}");
}

#[test]
fn a_collision_is_a_failure_and_not_a_loss_refusal() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "a.csv", CSV);
    write_file(dir.path(), "a.parquet", KEPT);
    let output = run(dir.path(), &["a.csv", "--fail-on-loss"]);
    assert_eq!(output.status.code(), Some(1));
}

fn race(inputs: &[&str], flags: &[&str]) -> (tempfile::TempDir, Output) {
    until_published_first(|| {
        let dir = tempfile::tempdir().unwrap();
        let data = big_csv();
        let mut command = iqleb();
        command.arg("convert").args(flags);
        for name in inputs {
            command.arg(write_file(dir.path(), name, &data));
        }
        let destination = dir.path().join("a.parquet");
        run_publishing_when_staged(command, b"", dir.path(), &destination)
            .map(|output| (dir, output))
    })
}

#[test]
fn a_file_that_appears_during_the_conversion_is_kept_and_reported() {
    for inputs in [&["a.csv"][..], &["a.csv", "b.csv"]] {
        let (dir, output) = race(inputs, &["--json"]);
        assert_eq!(output.status.code(), Some(1), "{}", stderr_of(&output));
        let report = json(&output);
        assert_eq!(report["failed"], 1, "{report}");
        assert_eq!(
            report["results"][0]["errorKind"], "output-exists",
            "{report}"
        );
        assert_message(report["results"][0]["error"].as_str().unwrap(), "a.parquet");
        assert_eq!(read(dir.path(), "a.parquet"), LATE_WRITER);
        assert_eq!(dir.path().join("b.parquet").exists(), inputs.len() == 2);
        assert!(no_staging_file_remains(dir.path()));
    }
}

#[test]
fn a_file_that_appears_while_piped_input_converts_is_kept_and_reported() {
    let (dir, output) = until_published_first(|| {
        let dir = tempfile::tempdir().unwrap();
        let destination = dir.path().join("out.parquet");
        let mut command = iqleb();
        command
            .args(["convert", "-", "--from", "csv", "-o"])
            .arg(&destination);
        run_publishing_when_staged(command, big_csv().as_bytes(), dir.path(), &destination)
            .map(|output| (dir, output))
    });
    assert_eq!(output.status.code(), Some(1), "{}", stderr_of(&output));
    assert_message(&stderr_of(&output), "out.parquet");
    assert_eq!(read(dir.path(), "out.parquet"), LATE_WRITER);
}

#[test]
fn overwrite_reports_replacing_a_file_that_appears_during_the_conversion() {
    let (dir, output) = race(&["a.csv"], &["--overwrite", "--json"]);
    assert!(output.status.success(), "{}", stderr_of(&output));
    let report = json(&output);
    assert_eq!(report["results"][0]["replaced"], true, "{report}");
    assert_ne!(read(dir.path(), "a.parquet"), LATE_WRITER);
}

#[test]
fn a_dry_run_refuses_what_the_real_run_refuses() {
    let cases: &[(&[&str], &str)] = &[
        (&["a.csv"], "a.parquet"),
        (&["a.csv", "b.csv"], "b.parquet"),
        (&["a.csv", "--output-dir", "out"], "out/a.parquet"),
        (
            &["book.db", "--table", "all", "--to", "csv"],
            "book-two.csv",
        ),
        (&["a.png", "b.png", "--combine", "-o", "all.pdf"], "all.pdf"),
    ];
    for (args, name) in cases {
        let dir = inputs();
        write_file(dir.path(), name, KEPT);
        let output = run(dir.path(), &[args, &["--dry-run", "--json"][..]].concat());
        assert_eq!(output.status.code(), Some(1), "{args:?}");
        let plan = json(&output);
        assert_eq!(plan["refused"], 1, "{plan}");
        let real = json(&run(dir.path(), &[args, &["--json"][..]].concat()));
        for (planned, done) in plan["results"]
            .as_array()
            .unwrap()
            .iter()
            .zip(real["results"].as_array().unwrap())
        {
            assert_eq!(
                planned["status"] == "refused",
                done["status"] == "failed",
                "{plan}"
            );
            assert_eq!(planned["error"], done["error"], "{args:?}");
            assert!(planned.get("replaces").is_none(), "{plan}");
        }
    }
}

#[test]
fn a_dry_run_with_overwrite_says_what_would_be_replaced() {
    let dir = inputs();
    write_file(dir.path(), "b.parquet", KEPT);
    let args = ["a.csv", "b.csv", "--overwrite", "--dry-run"];
    let output = run(dir.path(), &[&args[..], &["--json"]].concat());
    assert_eq!(output.status.code(), Some(0));
    let plan = json(&output);
    assert_eq!(plan["would_convert"], 2, "{plan}");
    assert!(plan["results"][0].get("replaces").is_none(), "{plan}");
    assert_eq!(plan["results"][1]["replaces"], true, "{plan}");
    let stdout = stdout_of(&run(dir.path(), &args));
    assert!(
        stdout.contains("b.csv → b.parquet (would convert, replacing the existing file)"),
        "{stdout}"
    );
    assert!(
        stdout.contains("a.csv → a.parquet (would convert)"),
        "{stdout}"
    );
    assert_eq!(read(dir.path(), "b.parquet"), KEPT);
}

#[test]
fn a_material_library_that_the_conversion_does_not_write_is_no_collision() {
    let dir = tempfile::tempdir().unwrap();
    write_file(
        dir.path(),
        "part.stl",
        "solid part\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\nendloop\nendfacet\nendsolid part\n",
    );
    write_file(dir.path(), "part.mtl", KEPT);
    let output = run(dir.path(), &["part.stl", "--to", "obj"]);
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert_eq!(read(dir.path(), "part.mtl"), KEPT);
    let report = json(&run(dir.path(), &["part.stl", "--to", "obj", "--json"]));
    assert_eq!(
        report["results"][0]["errorKind"], "output-exists",
        "{report}"
    );
}

fn inputs() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("out")).unwrap();
    write_file(dir.path(), "a.csv", CSV);
    write_file(dir.path(), "b.csv", CSV);
    for name in ["a.png", "b.png"] {
        write_image(dir.path(), name, &flat(16, [10, 20, 30, 255]));
    }
    Connection::open(dir.path().join("book.db"))
        .unwrap()
        .execute_batch(
            "CREATE TABLE one (id INTEGER); INSERT INTO one VALUES (1);
             CREATE TABLE two (id INTEGER); INSERT INTO two VALUES (2);",
        )
        .unwrap();
    dir
}

#[test]
fn every_kind_of_conversion_reports_a_replaced_file_and_refuses_without_overwrite() {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../core/tests/fixtures");
    let routes = [
        ("people.csv", "parquet"),
        ("people.csv", "xlsx"),
        ("people.csv", "ods"),
        ("people.csv", "pdf"),
        ("pdf-outline/tagged.pdf", "docx"),
        ("pdf-outline/tagged.pdf", "markdown"),
        ("pdf-outline/tagged.pdf", "html"),
        ("pdf-outline/tagged.pdf", "epub"),
        ("pdf-outline/tagged.pdf", "pptx"),
        ("docx/lo-strong-emphasis.docx", "markdown"),
        ("docx/lo-strong-emphasis.docx", "plain-text"),
        ("mail/arabic-utf8.eml", "markdown"),
        ("deck-render/decks/small-slide.pptx", "png"),
        ("deck-render/decks/small-slide.pptx", "pdf"),
        ("fonts/latin.ttf", "woff2"),
        ("archives/linux/7zip.zip", "tar"),
        ("video/mp4-h264-flac.mp4", "mkv"),
        ("video/mp4-h264-flac.mp4", "flac"),
        ("video/mp4-mpeg2-mp3.mp4", "wav"),
    ];
    for (fixture, to) in routes {
        let dir = tempfile::tempdir().unwrap();
        let name = Path::new(fixture).file_name().unwrap();
        std::fs::copy(fixtures.join(fixture), dir.path().join(name)).unwrap();
        let name = name.to_str().unwrap();
        let args = [name, "--to", to, "-o", "out", "--json"];

        let report = json(&run(dir.path(), &args));
        assert_eq!(report["converted"], 1, "{name} to {to}: {report}");
        assert!(
            report["results"][0].get("replaced").is_none(),
            "{name} to {to}"
        );

        write_file(dir.path(), "out", KEPT);
        let report = json(&run(dir.path(), &args));
        assert_eq!(
            report["results"][0]["errorKind"], "output-exists",
            "{name} to {to}"
        );
        assert_eq!(read(dir.path(), "out"), KEPT, "{name} to {to}");

        let report = json(&run(dir.path(), &[&args[..], &["--overwrite"]].concat()));
        assert_eq!(
            report["results"][0]["replaced"], true,
            "{name} to {to}: {report}"
        );
    }
}

#[cfg(unix)]
#[test]
fn a_device_at_the_output_name_keeps_its_own_refusal() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "a.csv", CSV);
    let args = ["a.csv", "--to", "jsonl", "-o", "/dev/null", "--json"];
    let report = json(&run(dir.path(), &args));
    assert_eq!(
        report["results"][0]["errorFields"]["detailTag"], "output-not-regular-file",
        "{report}"
    );
}

#[test]
fn a_file_that_appears_while_images_are_combined_is_kept_and_reported() {
    let picture = image::RgbImage::from_fn(1200, 1200, |x, y| {
        let mixed = x.wrapping_mul(2_654_435_761) ^ y.wrapping_mul(1_597_334_677);
        image::Rgb([(mixed >> 7) as u8, (mixed >> 13) as u8, (mixed >> 19) as u8])
    });
    let (dir, output) = until_published_first(|| {
        let dir = tempfile::tempdir().unwrap();
        for name in ["a.png", "b.png", "c.png"] {
            picture.save(dir.path().join(name)).unwrap();
        }
        let mut command = iqleb();
        command.current_dir(dir.path()).args([
            "convert",
            "a.png",
            "b.png",
            "c.png",
            "--combine",
            "-o",
            "all.pdf",
            "--json",
        ]);
        let destination = dir.path().join("all.pdf");
        run_publishing_when_staged(command, b"", dir.path(), &destination)
            .map(|output| (dir, output))
    });
    assert_eq!(output.status.code(), Some(1), "{}", stderr_of(&output));
    let report = json(&output);
    assert_eq!(
        report["results"][0]["errorKind"], "output-exists",
        "{report}"
    );
    assert_eq!(report["results"][0]["inputs"].as_array().unwrap().len(), 3);
    assert_eq!(read(dir.path(), "all.pdf"), LATE_WRITER);
}
