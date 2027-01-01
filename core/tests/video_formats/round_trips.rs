use iqleb_core::video::{Container, ContainerInfo, Packet, StreamDetail, StreamKind, VideoLimits};

use super::support::*;

const TOLERANCE_MICROS: i64 = 12;

fn stream_packets(packets: &[Packet], stream: usize) -> Vec<&Packet> {
    packets.iter().filter(|p| p.stream == stream).collect()
}

fn offsets(
    info: &ContainerInfo,
    packets: &[&Packet],
    stream: usize,
    out: (&ContainerInfo, &[&Packet], usize),
) -> Vec<i64> {
    let (out_info, out_packets, out_stream) = out;
    packets
        .iter()
        .zip(out_packets)
        .map(|(a, b)| {
            presented_micros(
                &out_info.container,
                &out_info.streams[out_stream],
                b.pts.unwrap(),
            ) - presented_micros(&info.container, &info.streams[stream], a.pts.unwrap())
        })
        .collect()
}

fn check_pair(name: &str, target: Container) {
    let input = fixture(name);
    let limits = VideoLimits::default();
    let (source, source_packets) = read_all(&input, &limits).unwrap();
    let remuxed = remux(&input, target);
    if !carried(&source, target) {
        let error = remuxed.result.unwrap_err();
        assert_eq!(
            error.kind(),
            "video-codec-not-carried",
            "{name} -> {target:?}"
        );
        assert!(!remuxed.output.exists());
        return;
    }
    let report = remuxed
        .result
        .unwrap_or_else(|e| panic!("{name} -> {target:?}: {e}"));
    let (output, output_packets) = read_all(&remuxed.output, &limits).unwrap();
    assert_eq!(output.container, target.name(), "{name}");
    let mut shifts = Vec::new();
    for (slot, kind) in [StreamKind::Video, StreamKind::Audio]
        .into_iter()
        .enumerate()
    {
        let Some(stream) = first_of(&source, kind) else {
            continue;
        };
        let out_stream = first_of(&output, kind).unwrap();
        assert_eq!(out_stream, slot, "{name}");
        let a = stream_packets(&source_packets, stream);
        let b = stream_packets(&output_packets, out_stream);
        assert_eq!(
            a.len(),
            b.len(),
            "{name} -> {target:?} {kind:?} packet count"
        );
        for (x, y) in a.iter().zip(&b) {
            assert_eq!(x.data, y.data, "{name} -> {target:?} {kind:?} payload");
            if kind == StreamKind::Video {
                assert_eq!(x.keyframe, y.keyframe, "{name} -> {target:?} keyframe");
            }
        }
        let deltas = offsets(&source, &a, stream, (&output, &b, out_stream));
        let low = *deltas.iter().min().unwrap();
        let high = *deltas.iter().max().unwrap();
        assert!(
            high - low <= TOLERANCE_MICROS,
            "{name} -> {target:?} {kind:?} timing drifts by {}",
            high - low
        );
        shifts.push(low);
        let (from, to) = (&source.streams[stream], &output.streams[out_stream]);
        assert_eq!(from.codec, to.codec, "{name}");
        match (&from.detail, &to.detail) {
            (StreamDetail::Video(x), StreamDetail::Video(y)) => {
                assert_eq!(
                    (x.width, x.height, x.rotation),
                    (y.width, y.height, y.rotation),
                    "{name} -> {target:?}"
                );
                if source.declared_packets.is_some() {
                    assert_eq!(
                        x.frame_rate.is_variable(),
                        y.frame_rate.is_variable(),
                        "{name} -> {target:?} frame rate"
                    );
                }
                assert_eq!(x.hdr, y.hdr, "{name} -> {target:?} hdr");
                assert_eq!(
                    (x.primaries, x.transfer, x.matrix),
                    (y.primaries, y.transfer, y.matrix),
                    "{name} -> {target:?} colour"
                );
            }
            (StreamDetail::Audio(x), StreamDetail::Audio(y)) => {
                assert_eq!(x, y, "{name} -> {target:?}")
            }
            _ => panic!("{name}: stream kinds differ"),
        }
    }
    if let [video, audio] = shifts[..] {
        assert!(
            (video - audio).abs() <= TOLERANCE_MICROS,
            "{name} -> {target:?}: audio and video drift apart by {} us",
            video - audio
        );
    }
    assert_eq!(
        output.chapters.len(),
        source.chapters.len(),
        "{name} -> {target:?} chapters"
    );
    assert_eq!(report.packets_copied, output_packets.len() as u64);
}

#[test]
fn every_fixture_remuxes_into_every_container_that_carries_its_codecs() {
    for name in FIXTURES {
        for target in TARGETS {
            check_pair(name, target);
        }
    }
}

#[test]
fn a_remux_of_a_remux_keeps_every_packet() {
    let first = remux(&fixture("mov-hevc-aac-rotated.mov"), Container::Mkv);
    first.result.unwrap();
    let second = remux(&first.output, Container::Mp4);
    second.result.unwrap();
    let limits = VideoLimits::default();
    let (_, original) = read_all(&fixture("mov-hevc-aac-rotated.mov"), &limits).unwrap();
    let (info, back) = read_all(&second.output, &limits).unwrap();
    let payloads = |packets: &[Packet]| {
        let mut all: Vec<Vec<u8>> = packets.iter().map(|p| p.data.clone()).collect();
        all.sort();
        all
    };
    assert_eq!(payloads(&original), payloads(&back));
    assert_eq!(info.streams[0].video().unwrap().rotation.degrees(), 270);
}

#[test]
fn mp4_and_mov_outputs_put_the_movie_header_before_the_media_data() {
    for (name, target) in [
        ("mkv-h264-flac.mkv", Container::Mp4),
        ("mp4-h264-aac.mp4", Container::Mov),
    ] {
        let remuxed = remux(&fixture(name), target);
        remuxed.result.unwrap();
        let bytes = std::fs::read(&remuxed.output).unwrap();
        let mut boxes = Vec::new();
        let mut at = 0;
        while at + 16 <= bytes.len() {
            let size = u64::from(u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap()));
            let size = if size == 1 {
                u64::from_be_bytes(bytes[at + 8..at + 16].try_into().unwrap())
            } else {
                size
            };
            boxes.push(String::from_utf8_lossy(&bytes[at + 4..at + 8]).into_owned());
            at += size as usize;
        }
        assert_eq!(at, bytes.len());
        assert_eq!(boxes, ["ftyp", "moov", "mdat"], "{target:?}");
    }
}

#[test]
fn fragmented_mp4_input_reads_every_fragment() {
    let limits = VideoLimits::default();
    let (fragmented, packets) = read_all(&fixture("mp4-fragmented.mp4"), &limits).unwrap();
    let (_, plain) = read_all(&fixture("mp4-h264-aac.mp4"), &limits).unwrap();
    assert_eq!(packets.len(), plain.len());
    assert_eq!(fragmented.declared_packets, None);
    let video = stream_packets(&packets, 0);
    assert!(video.windows(2).all(|w| w[0].dts <= w[1].dts));
    assert!(video.iter().any(|p| p.pts != p.dts));
    let keyframes: Vec<bool> = video.iter().map(|p| p.keyframe).collect();
    let plain_keyframes: Vec<bool> = stream_packets(&plain, 0)
        .iter()
        .map(|p| p.keyframe)
        .collect();
    assert_eq!(keyframes, plain_keyframes);
    assert!(keyframes.contains(&false));
}

#[test]
fn a_fragment_starts_at_its_declared_base_decode_time() {
    let mut bytes = std::fs::read(fixture("mp4-fragmented.mp4")).unwrap();
    let at = bytes.windows(4).position(|w| w == b"tfdt").unwrap() + 4;
    let base = 90_000_u64;
    if bytes[at] == 1 {
        bytes[at + 4..at + 12].copy_from_slice(&base.to_be_bytes());
    } else {
        bytes[at + 4..at + 8].copy_from_slice(&(base as u32).to_be_bytes());
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("shifted.mp4");
    std::fs::write(&path, &bytes).unwrap();
    let (_, packets) = read_all(&path, &VideoLimits::default()).unwrap();
    let first = packets.iter().find(|p| p.stream == 0).unwrap();
    assert_eq!(first.dts, Some(90_000));
}

#[test]
fn decode_times_derived_from_matroska_keep_composition_offsets_non_negative() {
    let remuxed = remux(&fixture("mkv-h264-flac.mkv"), Container::Mp4);
    remuxed.result.unwrap();
    let bytes = std::fs::read(&remuxed.output).unwrap();
    let at = bytes.windows(4).position(|w| w == b"ctts").unwrap() + 4;
    assert_eq!(bytes[at], 0, "ctts version");
}

#[test]
fn variable_frame_rate_survives_with_each_frame_keeping_its_own_time() {
    for target in [Container::Mp4, Container::Mkv, Container::Mov] {
        let remuxed = remux(&fixture("mp4-h264-vfr-screen.mp4"), target);
        remuxed.result.unwrap();
        let (info, packets) = read_all(&remuxed.output, &VideoLimits::default()).unwrap();
        assert!(
            info.streams[0].video().unwrap().frame_rate.is_variable(),
            "{target:?}"
        );
        let mut times: Vec<i64> = stream_packets(&packets, 0)
            .iter()
            .map(|p| info.streams[0].timebase.to_micros(p.pts.unwrap()))
            .collect();
        times.sort();
        let gaps: Vec<i64> = times.windows(2).map(|w| w[1] - w[0]).collect();
        assert!(
            gaps.iter().any(|gap| *gap >= 300_000),
            "{target:?}: {gaps:?}"
        );
    }
}

#[test]
fn chapters_and_global_tags_are_carried_between_families() {
    let remuxed = remux(&fixture("mkv-vp9-opus-chapters.mkv"), Container::Mp4);
    remuxed.result.unwrap();
    let back = remux(&remuxed.output, Container::WebM);
    back.result.unwrap();
    for path in [&remuxed.output, &back.output] {
        let (info, _) = read_all(path, &VideoLimits::default()).unwrap();
        let titles: Vec<_> = info
            .chapters
            .iter()
            .map(|c| c.title.clone().unwrap())
            .collect();
        assert_eq!(titles, ["Opening", "Close"]);
        assert_eq!(info.chapters[1].start_micros, 500_000);
        assert!(
            info.metadata
                .contains(&("title".to_string(), "Fixture title".to_string())),
            "{:?}",
            info.metadata
        );
        assert!(info
            .metadata
            .contains(&("artist".to_string(), "Iqleb".to_string())));
    }
}

#[test]
fn colour_and_hdr_signalling_travel_with_the_stream() {
    let limits = VideoLimits::default();
    let hdr = remux(&fixture("webm-av1-vorbis-hdr.webm"), Container::Mkv);
    hdr.result.unwrap();
    for path in [fixture("webm-av1-vorbis-hdr.webm"), hdr.output.clone()] {
        let (info, _) = read_all(&path, &limits).unwrap();
        let video = info.streams[0].video().unwrap();
        assert_eq!((video.primaries, video.transfer, video.matrix), (9, 16, 9));
        assert!(video.hdr.pq);
    }
    let to_mp4 = remux(&fixture("mkv-vp9-opus-chapters.mkv"), Container::Mp4);
    to_mp4.result.unwrap();
    let (written, _) = read_all(&to_mp4.output, &limits).unwrap();
    let video = written.streams[0].video().unwrap();
    assert_eq!(
        (
            video.primaries,
            video.transfer,
            video.matrix,
            video.color_range
        ),
        (1, 1, 1, iqleb_core::video::ColorRange::Limited)
    );
    let vpcc = &written.streams[0].config.codec_private;
    assert_eq!((vpcc.len(), vpcc[0], vpcc[4]), (12, 1, 0));
}

#[test]
fn large_files_stream_with_memory_bounded_by_the_queue_and_tables() {
    let remuxed = remux(&fixture("mp4-h264-aac.mp4"), Container::Mkv);
    let report = remuxed.result.unwrap();
    assert!(
        report.peak_memory_bytes < 8 << 20,
        "{}",
        report.peak_memory_bytes
    );
    let remuxed = remux(&fixture("mkv-h264-flac.mkv"), Container::Mp4);
    let report = remuxed.result.unwrap();
    assert!(
        report.peak_memory_bytes < 8 << 20,
        "{}",
        report.peak_memory_bytes
    );
}

#[test]
fn a_live_recording_with_clusters_of_unknown_size_reads_like_the_sized_file() {
    let limits = VideoLimits::default();
    let (live, live_packets) = read_all(&fixture("webm-vp8-vorbis-live.webm"), &limits).unwrap();
    let (_, sized_packets) = read_all(&fixture("webm-vp8-vorbis.webm"), &limits).unwrap();
    assert_eq!(live.container, "webm");
    assert_eq!(live_packets, sized_packets);
}

#[test]
fn a_matroska_codec_delay_becomes_an_mp4_edit_so_audio_stays_in_sync() {
    let remuxed = remux(&fixture("mkv-h264-two-aac-subtitle.mkv"), Container::Mp4);
    remuxed.result.unwrap();
    let (info, _) = read_all(&remuxed.output, &VideoLimits::default()).unwrap();
    let audio = &info.streams[1];
    let start = audio
        .edit_list
        .iter()
        .find(|segment| segment.media_time >= 0)
        .unwrap();
    assert_eq!(audio.timebase.to_micros(start.media_time), 21_000);
}

#[test]
fn matroska_omits_mp4_vp8_configuration_but_keeps_opus_headers() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("vp8.mp4");
    let mut mp4 = std::fs::read(fixture("mp4-vp9-opus.mp4")).unwrap();
    let entry = mp4.windows(4).position(|bytes| bytes == b"vp09").unwrap();
    mp4[entry..entry + 4].copy_from_slice(b"vp08");
    std::fs::write(&input, mp4).unwrap();

    let limits = VideoLimits::default();
    let (source, _) = read_all(&input, &limits).unwrap();
    assert_eq!(source.streams[0].codec, iqleb_core::video::Codec::Vp8);
    assert!(!source.streams[0].config.codec_private.is_empty());
    let opus = &source.streams[1].config.codec_private;
    assert!(opus.starts_with(b"OpusHead"));
    for target in [Container::Mkv, Container::WebM] {
        let remuxed = remux(&input, target);
        remuxed.result.unwrap();
        let (output, _) = read_all(&remuxed.output, &limits).unwrap();
        assert_eq!(output.streams[0].codec, iqleb_core::video::Codec::Vp8);
        assert!(
            output.streams[0].config.codec_private.is_empty(),
            "{target:?}"
        );
        assert_eq!(&output.streams[1].config.codec_private, opus);
    }
}
