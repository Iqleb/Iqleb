use std::collections::HashSet;
use std::path::{Path, PathBuf};

use iqleb_core::{
    allowed_outputs, convert, default_output_path, output_path_exists, route_maturity, routes,
    validate_output_path, ConvertOptions, DelimitedOutputOptions, Family, InputFormat, IqlebError,
    Maturity, OutputFormat,
};

use super::support::{write_input, zip_of};

fn advertised(input: InputFormat) -> HashSet<&'static str> {
    allowed_outputs(input)
        .iter()
        .map(|output| output.token())
        .collect()
}

fn sample_inputs(dir: &Path) -> Vec<PathBuf> {
    let mut square = b"P6\n64 64\n255\n".to_vec();
    square.resize(square.len() + 64 * 64 * 3, 128);
    let samples: [(&str, &[u8]); 6] = [
        ("table.csv", b"id,name\n1,ada\n2,grace\n"),
        ("rows.jsonl", b"{\"id\":1,\"name\":\"ada\"}\n"),
        ("square.ppm", &square),
        ("note.md", b"# Title\n\nBody text.\n"),
        ("talk.srt", b"1\n00:00:01,000 --> 00:00:02,500\nHello\n\n"),
        ("tri.obj", b"v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n"),
    ];
    let mut inputs: Vec<PathBuf> = samples
        .iter()
        .map(|(name, bytes)| write_input(dir, name, bytes))
        .collect();
    inputs.push(write_input(dir, "tone.wav", &wav_tone()));
    inputs.push(write_input(dir, "bundle.zip", &zip_of(&[("a.txt", "one")])));
    for fixture in [
        "fonts/NotoSans-Regular.ttf",
        "tests/fixtures/video/mp4-h264-aac.mp4",
    ] {
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join(fixture);
        let name = source.file_name().unwrap().to_str().unwrap();
        inputs.push(write_input(dir, name, &std::fs::read(&source).unwrap()));
    }
    let derived = [
        ("table.csv", "made.parquet", OutputFormat::Parquet),
        ("table.csv", "made.xlsx", OutputFormat::Xlsx),
        ("table.csv", "made.json", OutputFormat::Json),
        ("square.ppm", "made.png", OutputFormat::Png),
        ("note.md", "made.docx", OutputFormat::Docx),
        ("note.md", "made.epub", OutputFormat::Epub),
        ("talk.srt", "made.vtt", OutputFormat::Vtt),
        ("tri.obj", "made.stl", OutputFormat::Stl),
        ("bundle.zip", "made.tar", OutputFormat::Tar),
    ];
    for (from, name, to) in derived {
        let output = dir.join(name);
        let options = ConvertOptions {
            to,
            ..Default::default()
        };
        convert(&dir.join(from), &output, &options, |_| {}).unwrap();
        inputs.push(output);
    }
    inputs
}

fn wav_tone() -> Vec<u8> {
    let data = vec![0u8; 1600];
    let mut wav = b"RIFF".to_vec();
    wav.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&8000u32.to_le_bytes());
    wav.extend_from_slice(&16000u32.to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&(data.len() as u32).to_le_bytes());
    wav.extend_from_slice(&data);
    wav
}

#[test]
fn every_family_is_reachable_from_the_output_formats() {
    let families: HashSet<&str> = OutputFormat::ALL
        .iter()
        .map(|format| format.family().label())
        .collect();

    assert_eq!(families.len(), Family::ALL.len());
}

#[test]
fn every_output_format_round_trips_through_its_token() {
    for format in OutputFormat::ALL {
        assert_eq!(
            OutputFormat::from_token(format.token()),
            Some(format),
            "{format:?}"
        );
        assert!(!format.menu_label().is_empty());
    }
}

#[test]
fn the_input_list_holds_the_formats_that_have_no_extension_of_their_own() {
    for input in [
        InputFormat::PlainText,
        InputFormat::HtmlTables,
        InputFormat::Gzip,
        InputFormat::Zstd,
        InputFormat::Xz,
        InputFormat::Bzip2,
    ] {
        assert!(InputFormat::ALL.contains(&input), "{input:?}");
    }
}

#[test]
fn allowed_outputs_and_routes_and_maturity_agree_for_every_input_format() {
    for input in InputFormat::ALL {
        let outputs = allowed_outputs(input);
        let routed: Vec<OutputFormat> = routes(input).iter().map(|route| route.output).collect();
        assert!(!outputs.is_empty(), "{input:?}");
        assert!(!input.label().is_empty());
        assert_eq!(advertised(input).len(), outputs.len(), "{input:?}");
        assert!(
            outputs.iter().all(|output| routed.contains(output)),
            "{input:?}"
        );

        for output in OutputFormat::ALL {
            let maturity = route_maturity(input, output);
            assert_eq!(
                maturity.is_some(),
                routed.contains(&output),
                "{input:?} to {output:?}"
            );
            assert!(maturity.is_none_or(|m| Maturity::ALL.contains(&m)));
        }
    }
}

#[test]
fn default_output_paths_keep_the_stem_and_take_the_target_extension() {
    for output in OutputFormat::ALL {
        let path = default_output_path(Path::new("folder/report.csv"), output);

        assert_eq!(path.parent(), Some(Path::new("folder")));
        assert_eq!(
            path.file_name().unwrap().to_str(),
            Some(format!("report.{}", output.extension()).as_str())
        );
        validate_output_path(&path).unwrap();
    }
}

#[test]
fn output_path_helpers_tell_a_caller_what_a_destination_would_do() {
    let dir = tempfile::tempdir().unwrap();
    let present = write_input(dir.path(), "here.csv", b"a\n");

    assert!(output_path_exists(&present));
    assert!(!output_path_exists(&dir.path().join("absent.csv")));
    let trailing = PathBuf::from(format!("{}/", dir.path().join("out.csv").display()));
    assert!(matches!(
        validate_output_path(&trailing),
        Err(IqlebError::WriteFailed { .. })
    ));
}

#[test]
fn advertised_targets_of_sample_inputs_convert_unless_the_file_content_rules_them_out() {
    let dir = tempfile::tempdir().unwrap();
    let mut failures = Vec::new();

    for input in sample_inputs(dir.path()) {
        let format = InputFormat::from_path(&input).unwrap();
        for &to in allowed_outputs(format) {
            let folder = dir.path().join(format!(
                "{}-{}",
                input.file_name().unwrap().to_str().unwrap(),
                to.token()
            ));
            std::fs::create_dir(&folder).unwrap();
            let output = folder.join(format!("out.{}", to.extension()));
            let options = ConvertOptions {
                to,
                frame_rate: (to == OutputFormat::MicroDvd).then_some(25.0),
                delimited: DelimitedOutputOptions {
                    delimiter: (to == OutputFormat::DelimitedText).then_some(b';'),
                    ..Default::default()
                },
                ..Default::default()
            };

            if let Err(error) = convert(&input, &output, &options, |_| {}) {
                assert!(!output.exists(), "{error}");
                let name = input.file_name().unwrap().to_str().unwrap().to_string();
                failures.push((name, to.token(), error.kind()));
            }
        }
    }

    failures.sort();
    let expected = [
        ("bundle.zip", "zip", "archive-refused"),
        ("mp4-h264-aac.mp4", "aiff", "video-refused"),
        ("mp4-h264-aac.mp4", "au", "video-refused"),
        ("mp4-h264-aac.mp4", "caf", "video-refused"),
        ("mp4-h264-aac.mp4", "flac", "video-refused"),
        ("mp4-h264-aac.mp4", "wav", "video-refused"),
        ("mp4-h264-aac.mp4", "webm", "video-refused"),
        ("tone.wav", "wav", "unsupported-conversion"),
    ]
    .map(|(name, to, kind)| (name.to_string(), to, kind));
    assert_eq!(failures, expected);
}
