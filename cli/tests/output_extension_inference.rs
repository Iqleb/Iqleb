use crate::common;

use common::{inspect_json, iqleb, run_with_stdin, stderr_of, stdout_of, write_file};
use serde_json::Value;
use std::path::{Path, PathBuf};

const CSV: &str = "id,name\n1,Amina\n2,Omar\n";
const JSONL: &str = "{\"id\":1,\"name\":\"Amina\"}\n{\"id\":2,\"name\":\"Omar\"}\n";

#[test]
fn macro_template_and_add_in_destinations_are_refused_with_an_xlsx_suggestion_and_left_untouched() {
    let dir = tempfile::tempdir().unwrap();
    let csv = write_file(dir.path(), "data.csv", CSV);
    for name in ["xlsm", "xltx", "xltm", "xlam"] {
        let upper = name.to_ascii_uppercase();
        let mixed = format!("X{}", &name[1..]);
        let trailing_dot = format!("{name}.");
        let trailing_space = format!("{name} ");
        let cases: [(&[&str], &str); 6] = [
            (&[], name),
            (&[], &upper),
            (&["--to", "xlsx"], name),
            (&["--to", "XLSX"], &mixed),
            (&["--to", "xlsx"], &trailing_dot),
            (&["--to", "xlsx"], &trailing_space),
        ];
        for (index, (flags, extension)) in cases.into_iter().enumerate() {
            for existing in [false, true] {
                let stem = format!("output-{name}-{index}-{existing}");
                let destination = dir.path().join(format!("{stem}.{extension}"));
                if existing {
                    std::fs::write(&destination, b"sentinel").unwrap();
                }
                let output = iqleb()
                    .arg("convert")
                    .args(flags)
                    .arg(&csv)
                    .arg("-o")
                    .arg(&destination)
                    .output()
                    .unwrap();
                assert!(!output.status.success(), "{}", destination.display());
                let message = stderr_of(&output);
                let suggestion = dir
                    .path()
                    .join(format!("{stem}.xlsx"))
                    .display()
                    .to_string();
                assert!(message.contains(&suggestion), "{message}");
                assert!(!message.contains("--to parquet"), "{message}");
                if existing {
                    assert_eq!(std::fs::read(&destination).unwrap(), b"sentinel");
                } else {
                    assert!(!destination.exists());
                }
            }
        }
        let piped = dir.path().join(format!("piped.{name}"));
        let target = piped.to_str().unwrap();
        let output = run_with_stdin(&["convert", "-", "--from", "csv", "-o", target], CSV);
        assert!(!output.status.success());
        let message = stderr_of(&output);
        let suggestion = piped.with_extension("xlsx").display().to_string();
        assert!(message.contains(&suggestion), "{message}");
        assert!(!piped.exists());
    }
}

#[test]
fn jfif_destination_infers_jpeg_from_png_and_jpeg() {
    let dir = tempfile::tempdir().unwrap();
    for input_extension in ["png", "jpg"] {
        let source = dir.path().join(format!("source.{input_extension}"));
        image::RgbImage::from_pixel(8, 6, image::Rgb([30, 80, 120]))
            .save(&source)
            .unwrap();
        for extension in ["jfif", "JFIF"] {
            let destination = dir.path().join(format!("output.{extension}"));
            let output = iqleb()
                .args(["convert", "--overwrite"])
                .arg(&source)
                .arg("-o")
                .arg(&destination)
                .output()
                .unwrap();
            assert!(output.status.success(), "{}", stderr_of(&output));
            let bytes = std::fs::read(&destination).unwrap();
            assert_eq!(
                image::guess_format(&bytes).unwrap(),
                image::ImageFormat::Jpeg
            );
            let decoded = image::load_from_memory(&bytes).unwrap();
            assert_eq!((decoded.width(), decoded.height()), (8, 6));
        }
    }
}

#[test]
fn incompatible_alias_destinations_are_rejected_without_writes() {
    let dir = tempfile::tempdir().unwrap();
    let csv = write_file(dir.path(), "data.csv", CSV);
    let workbook = dir.path().join("source.xlsx");
    let mut book = rust_xlsxwriter::Workbook::new();
    book.add_worksheet().write_string(0, 0, "name").unwrap();
    book.save(&workbook).unwrap();
    for (source, extension) in [(&csv, "jfif"), (&workbook, "xlsm")] {
        for existing in [false, true] {
            let destination = dir.path().join(format!("output-{existing}.{extension}"));
            if existing {
                std::fs::write(&destination, b"sentinel").unwrap();
            }
            let output = iqleb()
                .arg("convert")
                .arg(source)
                .arg("-o")
                .arg(&destination)
                .output()
                .unwrap();
            assert!(!output.status.success());
            assert!(stderr_of(&output).contains("--to"));
            if existing {
                assert_eq!(std::fs::read(&destination).unwrap(), b"sentinel");
            } else {
                assert!(!destination.exists());
            }
        }
    }
}

#[test]
fn csv_to_o_csv_without_to_is_refused_instead_of_writing_parquet_into_it() {
    let dir = tempfile::tempdir().unwrap();
    let csv = write_file(dir.path(), "data.csv", CSV);
    let destination = dir.path().join("output.csv");
    std::fs::write(&destination, b"sentinel").expect("seed the destination");

    let output = iqleb()
        .args(["convert"])
        .arg(&csv)
        .args(["-o"])
        .arg(&destination)
        .output()
        .expect("run iqleb convert");

    assert!(!output.status.success());
    let message = stderr_of(&output);
    assert!(message.contains("--to"), "{message}");
    assert_eq!(
        std::fs::read(&destination).unwrap(),
        b"sentinel",
        "a rejected inference must not touch the destination"
    );
}

#[test]
fn input_only_destination_extensions_are_refused_for_files_and_stdin() {
    let dir = tempfile::tempdir().unwrap();
    let csv = write_file(dir.path(), "data.csv", CSV);
    let markdown = write_file(dir.path(), "note.md", "# Title\n\nHello.\n");
    let read_only_extensions = ["xls", "xlsb", "avro", "orc", "db", "sqlite", "sqlite3"];

    for (index, extension) in read_only_extensions.into_iter().enumerate() {
        let suggestion = if matches!(extension, "xls" | "xlsb") {
            "xlsx"
        } else {
            "parquet"
        };
        for existing in [false, true] {
            let stem = format!("output-{index}-{existing}");
            let destination = dir.path().join(format!("{stem}.{extension}"));
            if existing {
                std::fs::write(&destination, b"sentinel").unwrap();
            }
            let output = iqleb()
                .arg("convert")
                .arg(&csv)
                .arg("-o")
                .arg(&destination)
                .output()
                .expect("run iqleb convert");

            assert!(!output.status.success(), "{}", destination.display());
            let message = stderr_of(&output);
            assert!(message.contains("--to"), "{message}");
            assert!(
                message.contains(&format!("-o output.{suggestion}")),
                "{message}"
            );
            if existing {
                assert_eq!(std::fs::read(&destination).unwrap(), b"sentinel");
            } else {
                assert!(!destination.exists(), "{}", destination.display());
            }
        }

        for compressed in [false, true] {
            let suffix = if compressed { ".gz" } else { "" };
            let destination = dir
                .path()
                .join(format!("stdin-{index}.{extension}{suffix}"));
            let output = run_with_stdin(
                &[
                    "convert",
                    "-",
                    "--from",
                    "csv",
                    "-o",
                    destination.to_str().unwrap(),
                ],
                CSV,
            );

            assert!(!output.status.success(), "{}", destination.display());
            let message = stderr_of(&output);
            assert!(message.contains("--to"), "{message}");
            assert!(
                message.contains(&format!("-o output.{suggestion}")),
                "{message}"
            );
            assert!(
                message.contains(&destination.display().to_string()),
                "{message}"
            );
            assert!(!destination.exists(), "{}", destination.display());
        }
    }

    let pdf = dir.path().join("note.pdf");
    let output = iqleb()
        .arg("convert")
        .arg(&markdown)
        .arg("-o")
        .arg(&pdf)
        .output()
        .expect("run iqleb convert");
    assert!(!output.status.success());
    let message = stderr_of(&output);
    assert!(message.contains("--to docx"), "{message}");
    assert!(message.contains("-o output.docx"), "{message}");
    assert!(!pdf.exists());
}

#[test]
fn csv_to_o_json_without_to_infers_json_instead_of_the_parquet_default() {
    let dir = tempfile::tempdir().unwrap();
    let csv = write_file(dir.path(), "data.csv", CSV);
    let destination = dir.path().join("output.json");

    let output = iqleb()
        .args(["convert"])
        .arg(&csv)
        .args(["-o"])
        .arg(&destination)
        .output()
        .expect("run iqleb convert");

    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    let written: Value = serde_json::from_str(&std::fs::read_to_string(&destination).unwrap())
        .expect("output.json must be real JSON, not Parquet bytes");
    assert_eq!(written[0]["name"], "Amina");
    assert_eq!(inspect_json(&destination)["format"], "json");
}

#[test]
fn parquet_to_o_parquet_without_to_infers_self_recompression_instead_of_the_csv_default() {
    let dir = tempfile::tempdir().unwrap();
    let parquet = seeded_parquet(dir.path());

    let destination = dir.path().join("output.parquet");
    let output = iqleb()
        .args(["convert"])
        .arg(&parquet)
        .args(["-o"])
        .arg(&destination)
        .output()
        .expect("run iqleb convert");

    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    let bytes = std::fs::read(&destination).unwrap();
    assert_eq!(
        &bytes[..4],
        b"PAR1",
        "output.parquet must be real Parquet, not CSV text"
    );
    assert_eq!(inspect_json(&destination)["format"], "parquet");
}

#[test]
fn parquet_to_o_docx_without_to_is_refused_as_a_cross_family_mismatch() {
    let dir = tempfile::tempdir().unwrap();
    let parquet = seeded_parquet(dir.path());

    let destination = dir.path().join("output.docx");
    let output = iqleb()
        .args(["convert"])
        .arg(&parquet)
        .args(["-o"])
        .arg(&destination)
        .output()
        .expect("run iqleb convert");

    assert!(!output.status.success());
    assert!(
        stderr_of(&output).contains("--to"),
        "{}",
        stderr_of(&output)
    );
    assert!(!destination.exists());
}

#[test]
fn explicit_to_still_overrides_a_conflicting_destination_extension() {
    let dir = tempfile::tempdir().unwrap();
    let csv = write_file(dir.path(), "data.csv", CSV);
    let destination = dir.path().join("output.csv");

    let output = iqleb()
        .args(["convert", "--to", "json"])
        .arg(&csv)
        .args(["-o"])
        .arg(&destination)
        .output()
        .expect("run iqleb convert");

    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    let written: Value = serde_json::from_str(&std::fs::read_to_string(&destination).unwrap())
        .expect("explicit --to json must win even with a .csv destination");
    assert_eq!(written[0]["name"], "Amina");
}

#[test]
fn an_unrecognized_destination_extension_keeps_the_family_default() {
    let dir = tempfile::tempdir().unwrap();
    let csv = write_file(dir.path(), "data.csv", CSV);
    let destination = dir.path().join("output.bak");

    let output = iqleb()
        .args(["convert"])
        .arg(&csv)
        .args(["-o"])
        .arg(&destination)
        .output()
        .expect("run iqleb convert");

    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    let bytes = std::fs::read(&destination).unwrap();
    assert_eq!(
        &bytes[..4],
        b"PAR1",
        "output.bak must be real Parquet (the family default), not another format"
    );
}

fn seeded_parquet(dir: &Path) -> PathBuf {
    let csv = write_file(dir, "seed.csv", CSV);
    let parquet = dir.join("data.parquet");
    let seed = iqleb()
        .args(["convert", "--to", "parquet", "-o"])
        .arg(&parquet)
        .arg(&csv)
        .output()
        .expect("seed a real parquet file");
    assert!(seed.status.success(), "stderr: {}", stderr_of(&seed));
    parquet
}

fn restored_jsonl(path: &Path) -> String {
    let output = iqleb()
        .args(["convert", "--to", "jsonl", "-o", "-"])
        .arg(path)
        .output()
        .expect("read the destination back");
    assert!(
        output.status.success(),
        "{}: {}",
        path.display(),
        stderr_of(&output)
    );
    stdout_of(&output)
}

#[test]
fn parquet_to_o_json_gz_without_to_writes_compressed_json_instead_of_gzipped_csv() {
    let dir = tempfile::tempdir().unwrap();
    let parquet = seeded_parquet(dir.path());
    for (name, flags) in [
        ("output.json.gz", &[][..]),
        ("flagged.json.gz", &["--output-compression", "gzip"][..]),
    ] {
        let destination = dir.path().join(name);
        let output = iqleb()
            .arg("convert")
            .arg(&parquet)
            .args(flags)
            .arg("-o")
            .arg(&destination)
            .output()
            .expect("run iqleb convert");
        assert!(output.status.success(), "{name}: {}", stderr_of(&output));
        assert_eq!(restored_jsonl(&destination), JSONL, "{name}");
    }
}

#[test]
fn csv_to_o_wrapped_json_without_to_infers_json_through_every_compression_suffix() {
    let dir = tempfile::tempdir().unwrap();
    let csv = write_file(dir.path(), "data.csv", CSV);
    for suffix in ["gz", "zst", "zstd", "bz2", "xz", "lzma"] {
        let destination = dir.path().join(format!("output.json.{suffix}"));
        let output = iqleb()
            .arg("convert")
            .arg(&csv)
            .arg("-o")
            .arg(&destination)
            .output()
            .expect("run iqleb convert");
        assert!(output.status.success(), "{suffix}: {}", stderr_of(&output));
        assert_eq!(restored_jsonl(&destination), JSONL, "{suffix}");
    }
}

#[cfg(windows)]
#[test]
fn windows_trailing_destination_dots_and_spaces_preserve_inferred_formats() {
    let dir = tempfile::tempdir().unwrap();
    let csv = write_file(dir.path(), "data.csv", CSV);
    for (index, extension) in ["xlsm.", "xlsm "].into_iter().enumerate() {
        for existing in [false, true] {
            let stem = format!("refused-{index}-{existing}");
            let destination = dir.path().join(format!("{stem}.{extension}"));
            if existing {
                std::fs::write(&destination, b"sentinel").unwrap();
            }
            let output = iqleb()
                .args(["convert"])
                .arg(&csv)
                .arg("-o")
                .arg(&destination)
                .output()
                .unwrap();
            assert!(!output.status.success(), "{}", destination.display());
            let message = stderr_of(&output);
            let suggestion = dir
                .path()
                .join(format!("{stem}.xlsx"))
                .display()
                .to_string();
            assert!(message.contains(&suggestion), "{message}");
            if existing {
                assert_eq!(std::fs::read(&destination).unwrap(), b"sentinel");
            } else {
                assert!(!destination.exists());
            }
        }
    }
    let piped = dir.path().join("piped.xlsm.");
    let output = run_with_stdin(
        &[
            "convert",
            "-",
            "--from",
            "csv",
            "-o",
            piped.to_str().unwrap(),
        ],
        CSV,
    );
    assert!(!output.status.success());
    let message = stderr_of(&output);
    assert!(message.contains(&dir.path().join("piped.xlsx").display().to_string()));
    assert!(!piped.exists());

    for (stem, extension) in [("dotted", "json."), ("spaced", "json ")] {
        let destination = dir.path().join(format!("{stem}.{extension}"));
        let output = iqleb()
            .args(["convert"])
            .arg(&csv)
            .arg("-o")
            .arg(&destination)
            .output()
            .unwrap();
        assert!(output.status.success(), "{}", stderr_of(&output));
        let written: Value = serde_json::from_slice(&std::fs::read(&destination).unwrap())
            .expect("Windows-trimmed .json destination contains JSON");
        assert_eq!(written[0]["name"], "Amina");
    }

    let parquet = seeded_parquet(dir.path());
    for (stem, extension) in [("dotted", "parquet."), ("spaced", "parquet ")] {
        let destination = dir.path().join(format!("{stem}.{extension}"));
        let output = iqleb()
            .args(["convert"])
            .arg(&parquet)
            .arg("-o")
            .arg(&destination)
            .output()
            .unwrap();
        assert!(output.status.success(), "{}", stderr_of(&output));
        let normalized_destination = dir.path().join(format!("{stem}.parquet"));
        let bytes = std::fs::read(&normalized_destination).unwrap();
        assert!(bytes.starts_with(b"PAR1"));
        assert_eq!(restored_jsonl(&normalized_destination), JSONL);
    }
}

#[test]
fn parquet_to_o_wrapped_parquet_or_docx_without_to_is_refused_without_writes() {
    let dir = tempfile::tempdir().unwrap();
    let parquet = seeded_parquet(dir.path());
    for (extension, hint) in [("parquet.gz", "compression suffix"), ("docx.gz", "--to")] {
        for existing in [false, true] {
            let destination = dir.path().join(format!("output-{existing}.{extension}"));
            if existing {
                std::fs::write(&destination, b"sentinel").unwrap();
            }
            let output = iqleb()
                .args(["convert", "--overwrite"])
                .arg(&parquet)
                .arg("-o")
                .arg(&destination)
                .output()
                .expect("run iqleb convert");
            assert!(!output.status.success(), "{extension}");
            let message = stderr_of(&output);
            assert!(message.contains(hint), "{extension}: {message}");
            if existing {
                assert_eq!(std::fs::read(&destination).unwrap(), b"sentinel");
            } else {
                assert!(!destination.exists(), "{extension}");
            }
        }
    }
}
