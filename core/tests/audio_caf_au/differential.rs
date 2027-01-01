use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use iqleb_core::audio::AuEncoding;
use iqleb_core::OutputFormat;

use super::g711_tables::{alaw_level, mulaw_level};
use super::support::*;

fn ffmpeg_available() -> bool {
    let found = Command::new("ffmpeg")
        .arg("-version")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success());
    if !found {
        eprintln!("ffmpeg is not on the path: the CAF and AU differential checks are skipped");
    }
    found
}

fn ffmpeg_pcm(path: &Path, format: &str, channels: u16, rate: u32) -> Vec<u8> {
    ffmpeg_try(path, format, channels, rate)
        .unwrap_or_else(|why| panic!("{}: {why}", path.display()))
}

fn ffmpeg_try(path: &Path, format: &str, channels: u16, rate: u32) -> Result<Vec<u8>, String> {
    let output = Command::new("ffmpeg")
        .args(["-v", "error", "-nostdin", "-i"])
        .arg(path)
        .args(["-f", format, "-ac", &channels.to_string(), "-ar"])
        .arg(rate.to_string())
        .arg("-")
        .stdin(Stdio::null())
        .output()
        .expect("ffmpeg runs");
    if output.status.success() {
        Ok(output.stdout)
    } else {
        Err(String::from_utf8_lossy(&output.stderr).into_owned())
    }
}

fn raw_format(wav: &WavParts) -> &'static str {
    match (wav.tag, wav.bits) {
        (3, 32) => "f32le",
        (3, 64) => "f64le",
        (_, 8) => "u8",
        (_, 16) => "s16le",
        (_, 24) => "s24le",
        (_, 32) => "s32le",
        other => panic!("{other:?}"),
    }
}

fn fixtures() -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = std::fs::read_dir(fixture(""))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| {
            matches!(
                path.extension().and_then(|e| e.to_str()),
                Some("caf" | "au")
            )
        })
        .collect();
    paths.sort();
    paths
}

fn compare_mp3(name: &str, ours: &WavParts, theirs: &[u8], frames: (usize, usize, usize)) {
    assert_eq!(raw_format(ours), "f32le", "{name}");
    let (priming, valid, remainder) = frames;
    let stride = usize::from(ours.channels) * 4;
    assert_eq!(ours.data.len(), valid * stride, "{name}");
    let samples = if theirs.len() == valid * stride {
        theirs
    } else {
        assert_eq!(
            theirs.len(),
            (priming + valid + remainder) * stride,
            "{name}"
        );
        &theirs[priming * stride..(priming + valid) * stride]
    };
    for (index, (a, b)) in ours
        .data
        .as_chunks::<4>()
        .0
        .iter()
        .zip(samples.as_chunks::<4>().0)
        .enumerate()
    {
        let error = (f32::from_le_bytes(*a) - f32::from_le_bytes(*b)).abs();
        assert!(error < 1e-3, "{name}: sample {index} differs by {error}");
    }
    println!("{name}: {valid} frames within MP3 tolerance");
}

#[test]
#[ignore = "development only: needs ffmpeg on the path"]
fn ffmpeg_matches_the_valid_samples_of_caf_and_au_fixtures() {
    if !ffmpeg_available() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let fixtures = fixtures();
    assert!(fixtures.len() >= 11);
    let mut compared = 0;
    let mut mp3 = 0;
    for path in fixtures {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let output = dir.path().join("ours.wav");
        run(&path, &output, OutputFormat::Wav).unwrap();
        let ours = parse_wav(&std::fs::read(&output).unwrap());
        let packet_table = match name.as_str() {
            "mp3-mono22k.caf" => Some((22_050, 1, (1105, 11_025, 542))),
            "mp3-stereo.caf" => Some((44_100, 2, (1105, 22_050, 1037))),
            "mp3-untagged.caf" => Some((44_100, 2, (0, 24_192, 0))),
            _ => None,
        };
        if let Some((rate, channels, frames)) = packet_table {
            assert_eq!((ours.rate, ours.channels), (rate, channels), "{name}");
            let theirs = ffmpeg_pcm(&path, "f32le", channels, rate);
            compare_mp3(&name, &ours, &theirs, frames);
            mp3 += 1;
            continue;
        }
        let Ok(theirs) = ffmpeg_try(&path, raw_format(&ours), ours.channels, ours.rate) else {
            println!("{name}: ffmpeg cannot decode this file, not compared");
            continue;
        };
        compared += 1;
        assert!(
            ours.data == theirs,
            "{name}: {} against {} bytes",
            ours.data.len(),
            theirs.len()
        );
        println!("{name}: {} bytes identical", theirs.len());
    }
    assert_eq!(mp3, 3);
    assert!(compared >= 9, "{compared} fixtures compared");
}

#[test]
#[ignore = "development only: needs ffmpeg on the path"]
fn ffmpeg_decodes_every_output_of_every_fixture_to_the_same_samples() {
    if !ffmpeg_available() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    for path in fixtures() {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let source = dir.path().join("ours.wav");
        run(&path, &source, OutputFormat::Wav).unwrap();
        let wav_parts = parse_wav(&std::fs::read(&source).unwrap());
        for to in [
            OutputFormat::Caf,
            OutputFormat::Au,
            OutputFormat::Aiff,
            OutputFormat::Flac,
        ] {
            let float = wav_parts.tag == 3;
            if float && to == OutputFormat::Flac {
                continue;
            }
            let output = dir.path().join(format!("out.{}", extension(to)));
            run(&path, &output, to).unwrap();
            let theirs = ffmpeg_pcm(
                &output,
                raw_format(&wav_parts),
                wav_parts.channels,
                wav_parts.rate,
            );
            assert!(theirs == wav_parts.data, "{name} to {to:?}");
        }
    }
}

fn written_by_ffmpeg(args: &[&str], container: &str) -> Option<Vec<u8>> {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("src.wav");
    let samples = signal(Depth::S16, 2, 6_000);
    std::fs::write(&source, wav(44_100, 2, Depth::S16, &samples)).unwrap();
    let made = dir.path().join(format!("made.{container}"));
    let status = Command::new("ffmpeg")
        .args(["-v", "error", "-nostdin", "-y", "-i"])
        .arg(&source)
        .args(args)
        .arg(&made)
        .stdin(Stdio::null())
        .status()
        .unwrap();
    status.success().then(|| std::fs::read(made).unwrap())
}

#[test]
#[ignore = "development only: needs ffmpeg on the path"]
fn files_written_by_ffmpeg_decode_to_the_same_samples_here() {
    if !ffmpeg_available() {
        return;
    }
    let samples = signal(Depth::S16, 2, 6_000);
    let cases: [(&str, &[&str]); 7] = [
        ("au", &["-c:a", "pcm_s16be"]),
        ("au", &["-c:a", "pcm_s24be", "-sample_fmt", "s32"]),
        ("caf", &["-c:a", "pcm_s16le"]),
        ("caf", &["-c:a", "pcm_s16be"]),
        ("caf", &["-c:a", "pcm_s24be", "-sample_fmt", "s32"]),
        ("caf", &["-c:a", "alac"]),
        ("caf", &["-c:a", "alac", "-sample_fmt", "s32p"]),
    ];
    for (container, args) in cases {
        let Some(made) = written_by_ffmpeg(args, container) else {
            println!("ffmpeg cannot write {container} {args:?}: not compared");
            continue;
        };
        let wav = to_wav(&made, container).unwrap();
        let expected = if wav.bits == 16 {
            samples.clone()
        } else {
            samples
                .chunks(2)
                .flat_map(|pair| {
                    let value = i32::from(i16::from_le_bytes([pair[0], pair[1]])) << 16;
                    if wav.bits == 32 {
                        value.to_le_bytes().to_vec()
                    } else {
                        value.to_le_bytes()[1..].to_vec()
                    }
                })
                .collect()
        };
        assert!(wav.data == expected, "{container} {args:?}");
        println!("{container} {args:?}: identical");
    }
}

#[test]
#[ignore = "development only: needs ffmpeg on the path"]
fn ffmpeg_and_this_decoder_agree_on_every_g711_code() {
    if !ffmpeg_available() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let codes: Vec<u8> = (0..=255).collect();
    for (code, name, level) in [
        (AU_MULAW, "mulaw", mulaw_level as fn(u8) -> i16),
        (AU_ALAW, "alaw", alaw_level as fn(u8) -> i16),
    ] {
        let path = write_file(
            dir.path(),
            &format!("{name}.au"),
            &au_file(code, 8_000, 1, &codes, &[]),
        );
        let theirs = ffmpeg_pcm(&path, "s16le", 1, 8_000);
        let expected: Vec<u8> = codes.iter().flat_map(|c| level(*c).to_le_bytes()).collect();
        assert!(theirs == expected, "{name}");
    }
}

#[test]
#[ignore = "development only: needs ffmpeg on the path"]
fn ffmpeg_and_this_encoder_stay_within_one_level_on_every_16_bit_sample() {
    if !ffmpeg_available() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let bytes: Vec<u8> = (i16::MIN..=i16::MAX)
        .flat_map(|sample| sample.to_le_bytes())
        .collect();
    let source = write_file(dir.path(), "all.wav", &wav(8_000, 1, Depth::S16, &bytes));
    for (encoding, codec, ours_code, level) in [
        (
            AuEncoding::MuLaw,
            "pcm_mulaw",
            AU_MULAW,
            mulaw_level as fn(u8) -> i16,
        ),
        (
            AuEncoding::ALaw,
            "pcm_alaw",
            AU_ALAW,
            alaw_level as fn(u8) -> i16,
        ),
    ] {
        let mut levels: Vec<i16> = (0..=255).map(level).collect();
        levels.sort_unstable();
        levels.dedup();
        let rank = |code: u8| levels.binary_search(&level(code)).unwrap() as i32;
        let made = dir.path().join("made.au");
        let status = Command::new("ffmpeg")
            .args(["-v", "error", "-nostdin", "-y", "-i"])
            .arg(&source)
            .args(["-c:a", codec])
            .arg(&made)
            .stdin(Stdio::null())
            .status()
            .unwrap();
        assert!(status.success());
        let theirs = parse_au(&std::fs::read(&made).unwrap());
        assert_eq!(theirs.code, ours_code);
        let (au, _) = convert_with(
            &std::fs::read(&source).unwrap(),
            "wav",
            OutputFormat::Au,
            au_options(encoding),
        )
        .unwrap();
        let ours = parse_au(&au);
        let different = ours
            .data
            .iter()
            .zip(&theirs.data)
            .filter(|(a, b)| a != b)
            .count();
        println!(
            "{codec}: {different} of {} codes differ, all by at most one level",
            ours.data.len()
        );
        assert_eq!(ours.data.len(), theirs.data.len());
        assert!(ours
            .data
            .iter()
            .zip(&theirs.data)
            .all(|(a, b)| (rank(*a) - rank(*b)).abs() <= 1));
    }
}
