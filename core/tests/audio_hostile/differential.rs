use std::path::Path;
use std::process::{Command, Stdio};

use iqleb_core::OutputFormat;

use super::support::*;

const FRAMES: usize = 20_000;

fn ffmpeg_pcm(path: &Path, format: &str, channels: usize) -> Vec<u8> {
    let output = Command::new("ffmpeg")
        .args(["-v", "error", "-nostdin", "-i"])
        .arg(path)
        .args(["-f", format, "-ac", &channels.to_string(), "-"])
        .stdin(Stdio::null())
        .output()
        .expect("ffmpeg is installed");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    output.stdout
}

fn widened(depth: Depth, samples: &[u8]) -> Vec<u8> {
    let width = depth.bytes();
    samples
        .chunks(width)
        .flat_map(|sample| {
            let value = match depth {
                Depth::U8 => (i32::from(sample[0]) - 128) << 24,
                Depth::S16 => i32::from(i16::from_le_bytes(sample.try_into().unwrap())) << 16,
                Depth::S24 => i32::from_le_bytes([0, sample[0], sample[1], sample[2]]),
                Depth::S32 => i32::from_le_bytes(sample.try_into().unwrap()),
                Depth::F32 | Depth::F64 => unreachable!(),
            };
            value.to_le_bytes()
        })
        .collect()
}

#[test]
#[ignore = "development only: needs ffmpeg on the path"]
fn ffmpeg_decodes_every_output_to_exactly_the_source_samples() {
    for depth in Depth::INTEGER {
        for channels in [1_usize, 2] {
            let samples = signal(depth, channels, FRAMES);
            let expected = widened(depth, &samples);
            let dir = tempfile::tempdir().unwrap();
            let source = dir.path().join("src.wav");
            std::fs::write(&source, wav(44_100, channels as u16, depth, &samples)).unwrap();
            for to in [OutputFormat::Aiff, OutputFormat::Flac] {
                let output = dir.path().join(format!("out.{}", extension(to)));
                run(&source, &output, to).unwrap();
                assert!(
                    ffmpeg_pcm(&output, "s32le", channels) == expected,
                    "{depth:?} x{channels} to {to:?}"
                );
            }
        }
    }
}

#[test]
#[ignore = "development only: needs ffmpeg on the path"]
fn files_written_by_ffmpeg_decode_to_the_same_samples_here() {
    for (codec, depth) in [
        ("pcm_u8", Depth::U8),
        ("pcm_s16le", Depth::S16),
        ("pcm_s24le", Depth::S24),
        ("pcm_s32le", Depth::S32),
    ] {
        let samples = signal(depth, 2, FRAMES);
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("src.wav");
        std::fs::write(&source, wav(44_100, 2, depth, &samples)).unwrap();
        let big_endian = codec.replace("le", "be");
        let encodings = [
            ("aiff", vec!["-c:a".to_string(), big_endian]),
            (
                "flac",
                vec![
                    "-c:a".into(),
                    "flac".into(),
                    "-sample_fmt".into(),
                    "s16".into(),
                ],
            ),
        ];
        for (container, args) in encodings {
            if container == "flac" && depth != Depth::S16 {
                continue;
            }
            let made = dir.path().join(format!("made.{container}"));
            let status = Command::new("ffmpeg")
                .args(["-v", "error", "-nostdin", "-y", "-i"])
                .arg(&source)
                .args(&args)
                .arg(&made)
                .stdin(Stdio::null())
                .status()
                .unwrap();
            assert!(status.success());
            let back = dir.path().join("back.wav");
            run(&made, &back, OutputFormat::Wav).unwrap();
            assert_eq!(
                parse_wav(&std::fs::read(&back).unwrap()).data,
                samples,
                "{codec} in {container}"
            );
        }
    }
}

#[test]
#[ignore = "development only: needs ffmpeg on the path"]
fn mp3_matches_ffmpeg_within_lossy_tolerance() {
    let floats = |bytes: &[u8]| -> Vec<f32> {
        bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|sample| f32::from_le_bytes(*sample))
            .collect()
    };
    for name in [
        "cbr_stereo.mp3",
        "vbr_tagged.mp3",
        "mono_22k.mp3",
        "mpeg25_8k.mp3",
        "no_xing.mp3",
    ] {
        let source = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/mp3")
            .join(name);
        let dir = tempfile::tempdir().unwrap();
        let output = dir.path().join("out.wav");
        run(&source, &output, OutputFormat::Wav).unwrap();
        let parts = parse_wav(&std::fs::read(&output).unwrap());
        let ours = floats(&parts.data);
        let theirs = floats(&ffmpeg_pcm(&source, "f32le", usize::from(parts.channels)));
        assert_eq!(ours.len(), theirs.len(), "{name}");
        let worst = ours
            .iter()
            .zip(&theirs)
            .map(|(a, b)| (a - b).abs())
            .fold(0_f32, f32::max);
        assert!(worst < 1e-3, "{name}: {worst}");
    }
}
