use super::support::*;
use crate::common;
use crate::common::options::options_for;
use common::inspect;
use std::path::{Path, PathBuf};

#[test]
fn compressed_text_outputs_round_trip_through_iqleb() {
    let dir = tempfile::tempdir().unwrap();
    let csv = dir.path().join("source.csv");
    let jsonl = dir.path().join("source.jsonl");
    std::fs::write(&csv, CSV).unwrap();
    std::fs::write(
        &jsonl,
        "{\"id\":1,\"name\":\"Amina\",\"score\":87.5}\n{\"id\":2,\"name\":\"Omar\",\"score\":63.25}\n{\"id\":3,\"name\":\"Sara\",\"score\":91.0}\n",
    )
    .unwrap();
    let cases = [
        (&jsonl, "output.csv.gz", iqleb_core::OutputFormat::Csv),
        (&jsonl, "output.tsv.zstd", iqleb_core::OutputFormat::Tsv),
        (&csv, "output.jsonl.zst", iqleb_core::OutputFormat::Jsonl),
        (&jsonl, "output.csv.bz2", iqleb_core::OutputFormat::Csv),
        (&csv, "output.json.xz", iqleb_core::OutputFormat::Json),
        (&csv, "output.jsonl.lzma", iqleb_core::OutputFormat::Jsonl),
    ];

    for (input, name, to) in cases {
        let output = dir.path().join(name);
        let report = iqleb_core::convert(input, &output, &options_for(to), |_| {})
            .unwrap_or_else(|error| panic!("writing {name}: {error}"));
        assert!(report.output_bytes > 0, "{name} must not be empty");
        assert_eq!(inspect(&output).row_count, Some(3), "{name}");
        iqleb_core::verify_output(
            input,
            &output,
            to,
            report.rows,
            None,
            &iqleb_core::CsvOptions::default(),
            &Default::default(),
        )
        .unwrap_or_else(|error| panic!("verifying {name}: {error}"));
    }
}

fn input_for_output(dir: &Path, to: iqleb_core::OutputFormat) -> PathBuf {
    use iqleb_core::{convert, OutputFormat};
    match to.family() {
        iqleb_core::Family::Tabular => {
            let (name, content) = match to {
                OutputFormat::Csv => ("source.tsv", CSV.replace(',', "	")),
                _ => ("source.csv", CSV.to_owned()),
            };
            let path = dir.join(name);
            std::fs::write(&path, content).unwrap();
            path
        }
        family if family == iqleb_core::Family::Image || to == OutputFormat::Pdf => {
            let image = iqleb_image::DecodedImage::from_rgba8(2, 2, vec![200; 16]).unwrap();
            let path = dir.join("source.png");
            iqleb_image::encode_to_path(&path, &image, iqleb_image::ImageOptions::default())
                .unwrap();
            path
        }
        iqleb_core::Family::Audio => {
            let path = dir.join("source.wav");
            let mut file = b"RIFF".to_vec();
            file.extend(40_u32.to_le_bytes());
            file.extend(b"WAVEfmt ");
            file.extend(16_u32.to_le_bytes());
            file.extend([1, 0, 1, 0]);
            file.extend(8_000_u32.to_le_bytes());
            file.extend(16_000_u32.to_le_bytes());
            file.extend([2, 0, 16, 0]);
            file.extend(b"data");
            file.extend(4_u32.to_le_bytes());
            file.extend([0, 0, 1, 0]);
            std::fs::write(&path, file).unwrap();
            path
        }
        iqleb_core::Family::Subtitle => {
            let (name, content) = match to {
                OutputFormat::Srt => ("source.vtt", "WEBVTT\n\n00:01.000 --> 00:02.000\nAmina\n"),
                _ => ("source.srt", "1\n00:00:01,000 --> 00:00:02,000\nAmina\n"),
            };
            let path = dir.join(name);
            std::fs::write(&path, content).unwrap();
            path
        }
        iqleb_core::Family::Archive => {
            use std::io::Write;
            let path = dir.join("source.zip");
            let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
            zip.start_file("a.txt", zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(b"Amina").unwrap();
            zip.finish().unwrap();
            path
        }
        iqleb_core::Family::Presentation => {
            let path = dir.join("source.pdf");
            let content = "BT /F1 12 Tf 72 720 Td (Amina) Tj ET";
            let pdf = format!(
                "%PDF-1.7\n1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R >>\nendobj\n4 0 obj\n<< /Length {} >>\nstream\n{content}\nendstream\nendobj\ntrailer << /Root 1 0 R >>\n%%EOF\n",
                content.len()
            );
            std::fs::write(&path, pdf).unwrap();
            path
        }
        iqleb_core::Family::Model => {
            let (name, fixture) = match to {
                iqleb_core::OutputFormat::Obj => ("source.stl", "cube.binary.stl"),
                _ => ("source.obj", "plain.obj"),
            };
            let path = dir.join(name);
            std::fs::copy(
                Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("tests/fixtures/models")
                    .join(fixture),
                &path,
            )
            .unwrap();
            path
        }
        iqleb_core::Family::Font => {
            let (name, fixture) = match to {
                iqleb_core::OutputFormat::Ttf | iqleb_core::OutputFormat::Otf => {
                    ("source.woff", "metadata.woff")
                }
                _ => ("source.ttf", "latin.ttf"),
            };
            let path = dir.join(name);
            std::fs::copy(
                Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("tests/fixtures/fonts")
                    .join(fixture),
                &path,
            )
            .unwrap();
            path
        }
        iqleb_core::Family::Video => {
            let name = if to == iqleb_core::OutputFormat::Mkv {
                "mp4-h264-aac.mp4"
            } else {
                "mkv-vp9-opus-chapters.mkv"
            };
            let path = dir.join(name);
            std::fs::copy(
                Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("tests/fixtures/video")
                    .join(name),
                &path,
            )
            .unwrap();
            path
        }
        _ => {
            let markdown = dir.join("source.md");
            std::fs::write(&markdown, "# Title\n\nBody text\n").unwrap();
            if to != OutputFormat::Markdown {
                return markdown;
            }
            let docx = dir.join("source.docx");
            let options = options_for(OutputFormat::Docx);
            convert(&markdown, &docx, &options, |_| {}).unwrap();
            docx
        }
    }
}

#[test]
fn compressed_output_is_accepted_only_for_delimited_text_and_json() {
    use iqleb_core::OutputFormat;
    use std::io::Read;

    let accepted = [
        OutputFormat::Csv,
        OutputFormat::Tsv,
        OutputFormat::Psv,
        OutputFormat::DelimitedText,
        OutputFormat::Json,
        OutputFormat::Jsonl,
    ];
    for to in OutputFormat::ALL
        .into_iter()
        .filter(|to| *to != OutputFormat::Gz && !to.is_geodata())
    {
        let dir = tempfile::tempdir().unwrap();
        let input = input_for_output(dir.path(), to);
        let output = dir.path().join(format!("output.{}.gz", to.extension()));
        let sentinel = b"keep this existing output";
        std::fs::write(&output, sentinel).unwrap();
        let options = options_for(to);
        let result = iqleb_core::convert(&input, &output, &options, |_| {});

        if accepted.contains(&to) {
            result.unwrap_or_else(|error| panic!("{to}: {error}"));
            let mut text = String::new();
            flate2::read::MultiGzDecoder::new(std::fs::File::open(&output).unwrap())
                .read_to_string(&mut text)
                .unwrap_or_else(|error| panic!("{to}: output is not gzip: {error}"));
            assert!(text.contains("Amina"), "{to}: {text}");
        } else {
            let error = result.expect_err(&format!("{to}: compressed output must be refused"));
            assert_eq!(error.kind(), "unsupported-compressed-output", "{to}");
            assert_eq!(std::fs::read(&output).unwrap(), sentinel, "{to}");
        }
        assert!(
            holds_no_temporary(dir.path()),
            "{to}: no temporary output is left"
        );
    }
}
