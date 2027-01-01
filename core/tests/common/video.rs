use std::path::{Path, PathBuf};

use iqleb_core::video::{
    codec_delay, convert_video, muxer_for, open_demuxer, read_failure, Container, ContainerInfo,
    StreamInfo, StreamKind, UnknownDiskSpace, VideoError, VideoLimits, VideoOptions, VideoReport,
    VideoRequest,
};
use iqleb_core::{ConversionCancellation, OnExisting};

pub fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/video")
        .join(name)
}

pub struct Remuxed {
    pub _dir: tempfile::TempDir,
    pub output: PathBuf,
    pub result: Result<VideoReport, VideoError>,
}

pub fn remux_prepared(
    input: &Path,
    target: Container,
    limits: &VideoLimits,
    options: &VideoOptions,
    cancellation: &ConversionCancellation,
    prepare: impl FnOnce(&Path),
) -> Remuxed {
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join(format!("out.{}", target.name()));
    prepare(&output);
    let result = match open_demuxer(input, limits) {
        Ok(mut demuxer) => {
            let mut muxer = muxer_for(target).unwrap();
            let request = VideoRequest {
                input,
                output: &output,
                options,
                limits,
                on_existing: OnExisting::Replace,
                cancellation,
                disk: &UnknownDiskSpace,
            };
            convert_video(&request, &mut demuxer, &mut muxer, |_| {})
        }
        Err(error) => Err(read_failure(input, error)),
    };
    Remuxed {
        _dir: dir,
        output,
        result,
    }
}

pub fn remux_with(
    input: &Path,
    target: Container,
    limits: &VideoLimits,
    options: &VideoOptions,
    cancellation: &ConversionCancellation,
) -> Remuxed {
    remux_prepared(input, target, limits, options, cancellation, |_| {})
}

pub fn remux(input: &Path, target: Container) -> Remuxed {
    remux_with(
        input,
        target,
        &VideoLimits::default(),
        &VideoOptions::default(),
        &ConversionCancellation::new(),
    )
}

pub fn first_of(info: &ContainerInfo, kind: StreamKind) -> Option<usize> {
    info.streams.iter().position(|s| s.kind() == kind)
}

pub fn carried(source: &ContainerInfo, target: Container) -> bool {
    [StreamKind::Video, StreamKind::Audio]
        .iter()
        .filter_map(|kind| first_of(source, *kind))
        .all(|index| target.carries(&source.streams[index].codec))
}

pub fn presented_micros(container: &str, stream: &StreamInfo, pts: i64) -> i64 {
    let mut empty = 0;
    let mut media_time = 0;
    for segment in &stream.edit_list {
        if segment.media_time < 0 {
            empty += segment.duration as i64;
        } else {
            media_time = segment.media_time;
            break;
        }
    }
    let mut ticks = pts - media_time + empty;
    if matches!(container, "mkv" | "webm") {
        ticks -= codec_delay(stream);
    }
    stream.timebase.to_micros(ticks)
}
