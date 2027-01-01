use crate::common::error_fields::{field_text, tag_text};
use iqleb_core::{convert_on_existing, ConversionCancellation, ConvertOptions};
use iqleb_core::{OnExisting, OutputFormat};
use std::os::windows::fs::OpenOptionsExt;
use std::path::PathBuf;

const SHARE_READ_AND_WRITE: u32 = 0x1 | 0x2;
const OLD: &[u8] = b"old result";

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn wav() -> Vec<u8> {
    let mut bytes = b"RIFF".to_vec();
    bytes.extend(1636u32.to_le_bytes());
    bytes.extend(b"WAVEfmt ");
    bytes.extend(16u32.to_le_bytes());
    bytes.extend([1u16, 1].iter().flat_map(|value| value.to_le_bytes()));
    bytes.extend(
        [8000u32, 16000]
            .iter()
            .flat_map(|value| value.to_le_bytes()),
    );
    bytes.extend([2u16, 16].iter().flat_map(|value| value.to_le_bytes()));
    bytes.extend(b"data");
    bytes.extend(1600u32.to_le_bytes());
    bytes.resize(bytes.len() + 1600, 0);
    bytes
}

#[test]
fn every_output_kind_reports_a_held_result_as_a_refused_replacement() {
    let dir = tempfile::tempdir().unwrap();
    let write = |name: &str, bytes: &[u8]| {
        let path = dir.path().join(name);
        std::fs::write(&path, bytes).unwrap();
        path
    };
    let csv = write("table.csv", b"a,b\n1,2\n");
    let markdown = write("note.md", b"# Title\n\nText.\n");
    let svg = write(
        "dot.svg",
        br#"<svg xmlns="http://www.w3.org/2000/svg" width="2" height="2"/>"#,
    );
    let cases = [
        (csv.clone(), OutputFormat::Json),
        (csv.clone(), OutputFormat::Xlsx),
        (csv.clone(), OutputFormat::Ods),
        (csv.clone(), OutputFormat::Parquet),
        (csv.clone(), OutputFormat::Markdown),
        (markdown.clone(), OutputFormat::Html),
        (markdown.clone(), OutputFormat::Epub),
        (markdown.clone(), OutputFormat::Odt),
        (csv, OutputFormat::Pdf),
        (markdown.clone(), OutputFormat::PlainText),
        (markdown, OutputFormat::Docx),
        (fixture("odp/libreoffice-table.odp"), OutputFormat::Pptx),
        (svg, OutputFormat::Png),
        (write("tone.wav", &wav()), OutputFormat::Flac),
        (fixture("video/mkv-h264-flac.mkv"), OutputFormat::Mp4),
        (fixture("archives/windows/explorer.zip"), OutputFormat::Tar),
        (fixture("fonts/arabic.ttf"), OutputFormat::Woff),
        (fixture("models/cube.binary.stl"), OutputFormat::Ply),
        (fixture("captions/basic.srt"), OutputFormat::Vtt),
    ];
    let system = std::io::Error::from_raw_os_error(5).to_string();
    let mut wrong = Vec::new();
    for (index, (input, to)) in cases.into_iter().enumerate() {
        let output = dir.path().join(format!("out{index}.{}", to.extension()));
        std::fs::write(&output, OLD).unwrap();
        let held = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(SHARE_READ_AND_WRITE)
            .open(&output)
            .unwrap();
        let options = ConvertOptions {
            to,
            ..Default::default()
        };
        let token = ConversionCancellation::default();
        let result = convert_on_existing(
            &input,
            &output,
            &options,
            OnExisting::Replace,
            &token,
            |_| {},
        );
        drop(held);
        assert_eq!(std::fs::read(&output).unwrap(), OLD, "{to:?}");
        match result {
            Err(error)
                if tag_text(&error) == "output-replace-refused"
                    && field_text(&error, "innerMessage") == system => {}
            Err(error) => wrong.push(format!(
                "{to:?}: tag={} innerMessage={:?} {error}",
                tag_text(&error),
                field_text(&error, "innerMessage")
            )),
            Ok(_) => wrong.push(format!("{to:?}: replaced")),
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
