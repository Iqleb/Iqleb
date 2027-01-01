use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use iqleb_core::{inspect, Family, InputFormat, OutputFormat};

use super::support::{
    convert_cancelled_midway, flac_blocks, names, parse_wav, run, vorbis_entries,
};

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/ogg-vorbis")
        .join(name)
}

fn floats(bytes: &[u8]) -> Vec<f32> {
    bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|sample| f32::from_le_bytes(*sample))
        .collect()
}

fn rms(samples: &[f32], channels: usize, channel: usize) -> f64 {
    let picked: Vec<f64> = samples
        .iter()
        .skip(channel)
        .step_by(channels)
        .map(|sample| f64::from(*sample))
        .collect();
    (picked.iter().map(|value| value * value).sum::<f64>() / picked.len() as f64).sqrt()
}

fn to_wav(dir: &Path, name: &str) -> (iqleb_core::ConvertReport, super::support::WavParts) {
    let output = dir.join("out.wav");
    let report = run(&fixture(name), &output, OutputFormat::Wav).unwrap();
    (report, parse_wav(&std::fs::read(&output).unwrap()))
}

#[test]
fn stereo_vorbis_converts_to_float_wav_of_its_exact_length() {
    let dir = tempfile::tempdir().unwrap();
    let (report, wav) = to_wav(dir.path(), "stereo-tagged.ogg");
    assert_eq!(
        (wav.tag, wav.channels, wav.rate, wav.bits),
        (3, 2, 44_100, 32)
    );
    assert_eq!(wav.data.len(), 66_150 * 2 * 4);
    assert_eq!(
        report.notes,
        ["1 tag field cannot be stored in RIFF INFO chunks and was left out: cover art."]
    );
    let samples = floats(&wav.data);
    let (left, right) = (rms(&samples, 2, 0), rms(&samples, 2, 1));
    assert!(
        (0.08..0.1).contains(&left) && (0.08..0.1).contains(&right),
        "{left} {right}"
    );
}

#[test]
fn mono_oga_converts_at_its_own_rate() {
    let dir = tempfile::tempdir().unwrap();
    let (_, wav) = to_wav(dir.path(), "mono-22050.oga");
    assert_eq!((wav.channels, wav.rate), (1, 22_050));
    assert_eq!(wav.data.len(), 16_538 * 4);
}

#[test]
fn arabic_tags_and_cover_art_carry_into_flac() {
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("out.flac");
    let report = run(&fixture("stereo-tagged.ogg"), &output, OutputFormat::Flac).unwrap();
    let blocks = flac_blocks(&std::fs::read(&output).unwrap());
    let comment = &blocks.iter().find(|(kind, _)| *kind == 4).unwrap().1;
    let entries = vorbis_entries(comment);
    for expected in [
        "TITLE=أغنية الاختبار",
        "ARTIST=فرقة",
        "ALBUM=ألبوم",
        "TRACKNUMBER=3",
        "TRACKTOTAL=9",
        "DATE=2024",
        "GENRE=Test",
    ] {
        assert!(
            entries.iter().any(|entry| entry == expected),
            "{expected}: {entries:?}"
        );
    }
    let picture = &blocks.iter().find(|(kind, _)| *kind == 6).unwrap().1;
    let cover = std::fs::read(fixture("cover.png")).unwrap();
    assert!(picture.ends_with(&cover));
    assert!(report.notes.is_empty(), "{:?}", report.notes);
}

#[test]
fn a_cancellation_midway_publishes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.ogg");
    std::fs::copy(fixture("stereo-tagged.ogg"), &input).unwrap();
    let output = dir.path().join("out.flac");
    let error = convert_cancelled_midway(&input, &output, OutputFormat::Flac).unwrap_err();
    assert_eq!(error.kind(), "cancelled");
    assert_eq!(names(dir.path()), ["in.ogg"]);
}

#[test]
fn stereo_vorbis_converts_to_24_bit_alac_with_its_length_and_tags() {
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("out.m4a");
    let report = run(&fixture("stereo-tagged.ogg"), &output, OutputFormat::M4a).unwrap();
    assert!(report.notes.is_empty(), "{:?}", report.notes);
    let info = inspect(&output, None).unwrap();
    assert_eq!(info.format, InputFormat::M4a);
    let audio = info.audio.unwrap();
    assert_eq!(audio.codec, "ALAC");
    assert_eq!(audio.duration_seconds, Some(1.5));
    assert_eq!(
        (audio.sample_rate, audio.channels, audio.bit_depth),
        (44_100, 2, Some(24))
    );
    assert_eq!(audio.tag_count, 7);
}

#[test]
fn inspecting_ogg_vorbis_reports_the_stream_from_its_headers() {
    let info = inspect(&fixture("stereo-tagged.ogg"), None).unwrap();
    assert_eq!(info.format, InputFormat::OggVorbis);
    assert_eq!(info.family, Family::Audio);
    let audio = info.audio.unwrap();
    assert_eq!(
        (audio.container.as_str(), audio.codec.as_str()),
        ("Ogg", "Vorbis")
    );
    assert!(audio.lossy);
    assert_eq!(audio.duration_seconds, Some(1.5));
    assert_eq!(
        (audio.sample_rate, audio.channels, audio.bit_depth),
        (44_100, 2, None)
    );
    assert_eq!(audio.tag_count, 7);
}

#[test]
fn other_ogg_codecs_and_layouts_are_refused_by_name() {
    let dir = tempfile::tempdir().unwrap();
    for (name, wording) in [
        ("opus-in-ogg.ogg", "Opus audio"),
        ("two-streams.ogg", "several Ogg streams"),
        ("chained.ogg", "several Ogg streams"),
        (
            "surround-5.1.ogg",
            "has 6 channels; Iqleb decodes mono and stereo Vorbis only",
        ),
    ] {
        let output = dir.path().join("out.wav");
        let error = run(&fixture(name), &output, OutputFormat::Wav).unwrap_err();
        assert_eq!(error.kind(), "read-failed", "{name}");
        assert!(error.to_string().contains(wording), "{name}: {error}");
        assert!(!output.exists());
    }
}

#[test]
fn ogg_vorbis_is_an_input_only_beta_audio_format() {
    assert_eq!(
        InputFormat::from_extension("ogg"),
        Some(InputFormat::OggVorbis)
    );
    assert_eq!(
        InputFormat::from_extension("oga"),
        Some(InputFormat::OggVorbis)
    );
    assert_eq!(InputFormat::from_extension("opus"), None);
    assert!(InputFormat::OggVorbis.is_input_only());
    let routes = iqleb_core::routes(InputFormat::OggVorbis);
    let outputs: Vec<_> = routes.iter().map(|route| route.output).collect();
    assert_eq!(
        outputs,
        [
            OutputFormat::Wav,
            OutputFormat::Aiff,
            OutputFormat::Flac,
            OutputFormat::M4a,
            OutputFormat::Caf,
            OutputFormat::Au
        ]
    );
    assert!(routes
        .iter()
        .all(|route| route.maturity == iqleb_core::Maturity::Beta));
}

#[test]
#[ignore = "development only: needs ffmpeg on the path"]
fn ffmpeg_decodes_the_same_samples_from_every_fixture() {
    let dir = tempfile::tempdir().unwrap();
    for (name, channels) in [("stereo-tagged.ogg", 2), ("mono-22050.oga", 1)] {
        let (_, wav) = to_wav(dir.path(), name);
        let output = Command::new("ffmpeg")
            .args(["-v", "error", "-nostdin", "-c:a", "libvorbis", "-i"])
            .arg(fixture(name))
            .args(["-f", "f32le", "-"])
            .stdin(Stdio::null())
            .output()
            .expect("ffmpeg is installed");
        assert!(output.status.success());
        let (ours, theirs) = (floats(&wav.data), floats(&output.stdout));
        assert!(ours.len() <= theirs.len(), "{name}");
        let worst = ours
            .iter()
            .zip(&theirs)
            .map(|(a, b)| (a - b).abs())
            .fold(0.0_f32, f32::max);
        assert!(worst < 1e-4, "{name}: {worst} over {channels} channels");
    }
}

fn symphonia_interleaved(name: &str) -> (usize, Vec<f32>) {
    use symphonia_codec_vorbis::VorbisDecoder;
    use symphonia_core::codecs::audio::well_known::CODEC_ID_VORBIS;
    use symphonia_core::codecs::audio::{AudioCodecParameters, AudioDecoder, AudioDecoderOptions};
    use symphonia_core::packet::PacketRef;
    use symphonia_core::units::{Duration, Timestamp};

    let bytes = std::fs::read(fixture(name)).unwrap();
    let mut packets: Vec<Vec<u8>> = Vec::new();
    let mut open = false;
    let mut at = 0;
    while at < bytes.len() {
        let segments = usize::from(bytes[at + 26]);
        let lacing = &bytes[at + 27..at + 27 + segments];
        let mut body = at + 27 + segments;
        for lace in lacing {
            let end = body + usize::from(*lace);
            if !open {
                packets.push(Vec::new());
            }
            packets
                .last_mut()
                .unwrap()
                .extend_from_slice(&bytes[body..end]);
            open = *lace == 255;
            body = end;
        }
        at = body;
    }
    let channels = usize::from(packets[0][11]);
    let mut params = AudioCodecParameters::new();
    params.for_codec(CODEC_ID_VORBIS).with_extra_data(
        [&packets[0][..], &packets[2][..]]
            .concat()
            .into_boxed_slice(),
    );
    let mut decoder = VorbisDecoder::try_new(&params, &AudioDecoderOptions::default()).unwrap();
    let mut samples = Vec::new();
    let mut scratch = Vec::new();
    for packet in &packets[3..] {
        decoder
            .decode_ref(&PacketRef::new(0, Timestamp::ZERO, Duration::ZERO, packet))
            .unwrap()
            .copy_to_vec_interleaved::<f32>(&mut scratch);
        samples.extend_from_slice(&scratch);
    }
    (channels, samples)
}

fn assert_wav_order_gains(name: &str, gains: &[f64]) {
    let (channels, samples) = symphonia_interleaved(name);
    assert_eq!(channels, gains.len(), "{name}");
    let first = rms(&samples, channels, 0);
    for (channel, gain) in gains.iter().enumerate() {
        let ratio = rms(&samples, channels, channel) / first;
        assert!(
            (ratio - gain).abs() < 0.02,
            "{name}: channel {channel} has ratio {ratio:.3}, expected {gain}"
        );
    }
}

#[test]
#[ignore = "symphonia-codec-vorbis 0.6.1 decodes 3, 4 and 5 channels wrongly"]
fn symphonia_decodes_three_channel_vorbis_in_wav_order() {
    assert_wav_order_gains("multichannel-3.0.ogg", &[1.0, 0.9, 0.8]);
}

#[test]
#[ignore = "symphonia-codec-vorbis 0.6.1 decodes 3, 4 and 5 channels wrongly"]
fn symphonia_decodes_quad_vorbis_in_wav_order() {
    assert_wav_order_gains("multichannel-quad.ogg", &[1.0, 0.9, 0.6, 0.5]);
}

#[test]
#[ignore = "symphonia-codec-vorbis 0.6.1 decodes 3, 4 and 5 channels wrongly"]
fn symphonia_decodes_five_channel_vorbis_in_wav_order() {
    assert_wav_order_gains("multichannel-5.0.ogg", &[1.0, 0.9, 0.8, 0.6, 0.5]);
}

#[test]
#[ignore = "symphonia-codec-vorbis 0.6.1 decodes low-quality 5.1 wrongly"]
fn symphonia_decodes_low_quality_5_1_vorbis_in_wav_order() {
    assert_wav_order_gains("multichannel-5.1.ogg", &[1.0, 0.9, 0.8, 0.0, 0.6, 0.5]);
}
