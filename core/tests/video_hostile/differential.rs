use std::path::Path;
use std::process::{Command, Stdio};

use iqleb_core::video::{Container, StreamKind, VideoLimits};
use iqleb_core::ConversionCancellation;

use super::support::*;

const ALL_TARGETS: [Container; 4] = [
    Container::Mp4,
    Container::Mov,
    Container::Mkv,
    Container::WebM,
];

#[derive(Clone, Copy, PartialEq)]
enum Scope {
    Everything,
    AudioVideo,
}

fn tool(program: &str, args: &[&str], path: &Path, silent: bool) -> Result<Vec<u8>, String> {
    let output = Command::new(program)
        .args(["-v", "error"])
        .args(args)
        .arg(path)
        .stdin(Stdio::null())
        .output()
        .unwrap_or_else(|e| panic!("{program} is not installed: {e}"));
    if output.status.success() && (!silent || output.stderr.is_empty()) {
        Ok(output.stdout)
    } else {
        Err(String::from_utf8_lossy(&output.stderr).into_owned())
    }
}

fn probed_sizes(path: &Path, scope: Scope, silent: bool) -> Result<Vec<Vec<usize>>, String> {
    let streams = tool(
        "ffprobe",
        &[
            "-show_entries",
            "stream=index,codec_type",
            "-of",
            "csv=p=0",
            "-i",
        ],
        path,
        silent,
    )?;
    let types: Vec<String> = String::from_utf8_lossy(&streams)
        .lines()
        .map(|line| line.split(',').nth(1).unwrap_or_default().to_string())
        .collect();
    let packets = tool(
        "ffprobe",
        &[
            "-show_entries",
            "packet=stream_index,size",
            "-of",
            "csv=p=0",
            "-i",
        ],
        path,
        silent,
    )?;
    let mut sizes = vec![Vec::new(); types.len()];
    for line in String::from_utf8_lossy(&packets).lines() {
        let mut fields = line.split(',');
        let index: usize = fields.next().unwrap().parse().unwrap();
        let size: usize = fields.next().unwrap().parse().unwrap();
        if index >= sizes.len() {
            sizes.resize(index + 1, Vec::new());
        }
        sizes[index].push(size);
    }
    Ok(sizes
        .into_iter()
        .zip(types)
        .filter(|(sizes, kind)| {
            !sizes.is_empty()
                && (scope == Scope::Everything || matches!(kind.as_str(), "video" | "audio"))
        })
        .map(|(sizes, _)| sizes)
        .collect())
}

fn read_sizes(path: &Path, scope: Scope) -> Result<Vec<Vec<usize>>, String> {
    let (info, packets) = read_all(path, &VideoLimits::default()).map_err(|e| e.to_string())?;
    let mut sizes = vec![Vec::new(); info.streams.len()];
    for packet in packets {
        sizes[packet.stream].push(packet.data.len());
    }
    Ok(sizes
        .into_iter()
        .zip(&info.streams)
        .filter(|(sizes, stream)| {
            !sizes.is_empty()
                && (scope == Scope::Everything
                    || matches!(stream.kind(), StreamKind::Video | StreamKind::Audio))
        })
        .map(|(sizes, _)| sizes)
        .collect())
}

fn only_copied_bytes_differ(original: &Path, variant: &Path) -> bool {
    let limits = VideoLimits::default();
    let (Ok((info, packets)), Ok((damaged_info, damaged_packets))) =
        (read_all(original, &limits), read_all(variant, &limits))
    else {
        return false;
    };
    let same_layout = info.streams.len() == damaged_info.streams.len()
        && packets.len() == damaged_packets.len()
        && packets.iter().zip(&damaged_packets).all(|(a, b)| {
            (a.stream, a.pts, a.dts, a.duration, a.keyframe, a.data.len())
                == (b.stream, b.pts, b.dts, b.duration, b.keyframe, b.data.len())
        })
        && info
            .streams
            .iter()
            .zip(&damaged_info.streams)
            .all(|(a, b)| {
                a.codec == b.codec
                    && a.timebase == b.timebase
                    && a.detail == b.detail
                    && a.config.sample_entry == b.config.sample_entry
                    && a.config.codec_private.len() == b.config.codec_private.len()
            });
    let copied_bytes_differ = packets
        .iter()
        .zip(&damaged_packets)
        .any(|(a, b)| a.data != b.data)
        || info
            .streams
            .iter()
            .zip(&damaged_info.streams)
            .any(|(a, b)| a.config.codec_private != b.config.codec_private);
    same_layout && copied_bytes_differ
}

fn carried_by(path: &Path, target: Container) -> bool {
    let (info, _) = read_all(path, &VideoLimits::default()).unwrap();
    crate::common::video::carried(&info, target)
}

fn assert_outputs_hold_only_copied_streams(
    name: &str,
    source: &[Vec<usize>],
    targets: &[Container],
) {
    let path = fixture(name);
    for &target in targets {
        if !carried_by(&path, target) {
            continue;
        }
        let dir = tempfile::tempdir().unwrap();
        let output = dir.path().join(format!("out.{}", target.name()));
        convert_file(&path, &output, target);
        let copied = probed_sizes(&output, Scope::AudioVideo, true).unwrap();
        assert!(!copied.is_empty(), "{name} into {target:?}");
        for stream in &copied {
            assert!(
                source.contains(stream),
                "{name} into {target:?}: a stream of {} packets matches no source stream",
                stream.len()
            );
        }
    }
}

fn convert_file(input: &Path, output: &Path, target: Container) {
    run_file(
        input,
        output,
        target,
        &VideoLimits::default(),
        &ConversionCancellation::new(),
        |_| {},
    )
    .unwrap_or_else(|e| panic!("{} into {target:?}: {e}", input.display()));
}

#[test]
#[ignore = "development only: needs ffmpeg and ffprobe on the path"]
fn ffprobe_and_this_reader_find_the_same_packets_in_every_fixture() {
    for name in FIXTURES {
        let path = fixture(name);
        assert_eq!(
            read_sizes(&path, Scope::Everything).unwrap(),
            probed_sizes(&path, Scope::Everything, true).unwrap(),
            "{name}"
        );
    }
}

#[test]
#[ignore = "development only: needs ffmpeg and ffprobe on the path"]
fn ffprobe_finds_in_every_output_exactly_the_packets_that_were_copied() {
    for name in FIXTURES {
        let source = probed_sizes(&fixture(name), Scope::AudioVideo, true).unwrap();
        assert_outputs_hold_only_copied_streams(name, &source, &ALL_TARGETS);
    }
}

#[test]
#[ignore = "development only: needs ffmpeg and ffprobe on the path"]
fn ffmpeg_stream_copies_every_output_without_a_complaint() {
    for name in FIXTURES {
        let path = fixture(name);
        for target in ALL_TARGETS {
            if !carried_by(&path, target) {
                continue;
            }
            let dir = tempfile::tempdir().unwrap();
            let output = dir.path().join(format!("out.{}", target.name()));
            convert_file(&path, &output, target);
            let copied = Command::new("ffmpeg")
                .args(["-v", "error", "-nostdin", "-i"])
                .arg(&output)
                .args([
                    "-map", "0:v?", "-map", "0:a?", "-c", "copy", "-f", "null", "-",
                ])
                .stdin(Stdio::null())
                .output()
                .unwrap();
            assert!(
                copied.status.success() && copied.stderr.is_empty(),
                "{name} into {target:?}: {}",
                String::from_utf8_lossy(&copied.stderr)
            );
        }
    }
}

#[test]
#[ignore = "development only: needs ffmpeg and ffprobe on the path"]
fn files_written_by_ffmpeg_read_the_same_here_and_in_ffprobe() {
    for name in FIXTURES {
        let path = fixture(name);
        for extension in ["mp4", "mov", "mkv", "webm"] {
            let dir = tempfile::tempdir().unwrap();
            let made = dir.path().join(format!("made.{extension}"));
            let status = Command::new("ffmpeg")
                .args(["-v", "error", "-nostdin", "-y", "-i"])
                .arg(&path)
                .args(["-map", "0:v:0", "-map", "0:a:0?", "-c", "copy"])
                .arg(&made)
                .stdin(Stdio::null())
                .output()
                .unwrap();
            if !status.status.success() || !made.exists() {
                continue;
            }
            let ours = read_sizes(&made, Scope::AudioVideo)
                .unwrap_or_else(|e| panic!("{name} remuxed by ffmpeg into {extension}: {e}"));
            let theirs = probed_sizes(&made, Scope::AudioVideo, true).unwrap();
            assert_eq!(ours, theirs, "{name} remuxed by ffmpeg into {extension}");
        }
    }
}

#[test]
#[ignore = "development only: needs ffmpeg and ffprobe on the path"]
fn every_damaged_variant_this_reader_converts_is_a_file_ffprobe_reads_in_full() {
    let mut converted = 0;
    let mut stricter = 0;
    let mut looser = 0;
    let mut noisy = 0;
    let mut copied_damage = 0;
    for name in FIXTURES {
        let original = fixture(name);
        let bytes = std::fs::read(fixture(name)).unwrap();
        let extension = extension_of(name);
        let mut variants: Vec<(String, Vec<u8>)> = Vec::new();
        for cut in (0..bytes.len()).step_by(421) {
            variants.push((format!("cut at {cut}"), bytes[..cut].to_vec()));
        }
        for at in (0..bytes.len()).step_by(263) {
            let mut damaged = bytes.clone();
            damaged[at] ^= 0xFF;
            variants.push((format!("byte {at} flipped"), damaged));
        }
        for (what, variant) in variants {
            let outcome = convert_bytes(&variant, extension, Container::Mkv);
            let theirs_in = probed_sizes(&outcome.input, Scope::Everything, false);
            match &outcome.result {
                Ok(report) => {
                    converted += 1;
                    match probed_sizes(&outcome.output, Scope::Everything, true) {
                        Ok(copied) => {
                            let total: usize = copied.iter().map(Vec::len).sum();
                            assert_eq!(
                                total as u64, report.packets_copied,
                                "{name} {what}: ffprobe finds a different packet count in the output"
                            );
                        }
                        Err(complaint) => {
                            noisy += 1;
                            println!(
                                "noisy    {name} {what}: ffprobe says '{}'",
                                complaint.lines().next().unwrap_or_default()
                            );
                            if let Err(refusal) =
                                probed_sizes(&outcome.output, Scope::Everything, false)
                            {
                                assert!(
                                    only_copied_bytes_differ(&original, &outcome.input),
                                    "{name} {what}: ffprobe refuses the output: {refusal}"
                                );
                                copied_damage += 1;
                                println!(
                                    "copied-damage {name} {what}: ffprobe refuses the output '{}'",
                                    refusal.lines().next().unwrap_or_default()
                                );
                            }
                        }
                    }
                    if theirs_in.is_err() {
                        looser += 1;
                        println!("looser   {name} {what}: ffprobe refuses the input");
                    }
                }
                Err(error) => {
                    if theirs_in.is_ok_and(|sizes| !sizes.is_empty()) {
                        stricter += 1;
                        println!(
                            "stricter {name} {what}: {} while ffprobe reads it",
                            error.kind()
                        );
                    }
                }
            }
        }
    }
    println!(
        "{converted} converted ({noisy} with payload complaints from ffprobe, {copied_damage} of them with an output ffprobe refuses after damage inside a copied configuration or payload), {stricter} refused that ffprobe reads, {looser} converted that ffprobe refuses"
    );
}

#[test]
#[ignore = "development only: needs ffmpeg and ffprobe on the path"]
fn a_damaged_vorbis_setup_header_is_copied_unchecked_and_ffprobe_refuses_the_output() {
    let name = "webm-av1-vorbis-hdr.webm";
    let original = fixture(name);
    let mut bytes = std::fs::read(&original).unwrap();
    bytes[789] ^= 0xFF;
    let outcome = convert_bytes(&bytes, extension_of(name), Container::Mkv);
    outcome.result.as_ref().unwrap();
    assert!(only_copied_bytes_differ(&original, &outcome.input));
    probed_sizes(&outcome.output, Scope::Everything, false).expect_err("ffprobe reads the output");
}

#[test]
#[ignore = "development only: needs ffmpeg and ffprobe on the path"]
fn ffprobe_and_this_reader_find_the_same_packets_in_every_mp4_family_brand_fixture() {
    for name in BRAND_FIXTURES
        .into_iter()
        .filter(|name| !name.contains("fairplay"))
    {
        let path = fixture(name);
        assert_eq!(
            read_sizes(&path, Scope::AudioVideo).unwrap(),
            probed_sizes(&path, Scope::AudioVideo, true).unwrap(),
            "{name}"
        );
    }
}

#[test]
#[ignore = "development only: needs ffmpeg and ffprobe on the path"]
fn ffprobe_finds_in_every_mpeg_stream_output_packets_that_were_copied() {
    for name in MPEG_FIXTURES {
        let source = read_sizes(&fixture(name), Scope::AudioVideo).unwrap();
        assert_outputs_hold_only_copied_streams(name, &source, &[Container::Mp4, Container::Mkv]);
    }
}
