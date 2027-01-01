use std::path::Path;

use serde::Serialize;

use super::Inspection;
use crate::format::{Family, InputFormat};
use crate::video::{
    self as engine, build_plan, Container, ContainerInfo, FrameRate, Hdr, MuxerCaps, StreamDetail,
    StreamInfo, VideoOptions,
};
use crate::IqlebError;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts-export", ts(rename_all = "camelCase"))]
pub struct FrameRateInspection {
    pub variable: bool,
    pub fps: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts-export", ts(rename_all = "camelCase"))]
pub struct VideoStreamInspection {
    pub index: usize,
    pub kind: &'static str,
    pub codec: String,
    pub selected: bool,
    pub bitrate_bps: Option<u64>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub frame_rate: Option<FrameRateInspection>,
    pub rotation_degrees: Option<u16>,
    pub color_range: Option<&'static str>,
    pub hdr: Option<Hdr>,
    pub sample_rate: Option<u32>,
    pub channels: Option<u16>,
    pub edit_list_segments: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub language: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "ts-export", ts(as = "Option<Vec<String>>", optional))]
    pub left_out_by: Vec<&'static str>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts-export", ts(rename_all = "camelCase"))]
pub struct VideoInspection {
    pub container: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub brand: Option<String>,
    pub duration_seconds: Option<f64>,
    pub bitrate_bps: Option<u64>,
    pub streams: Vec<VideoStreamInspection>,
    pub chapter_count: usize,
    pub metadata_count: usize,
    pub remux_targets: Vec<&'static str>,
}

fn rounded(value: f64) -> f64 {
    (value * 1000.0).round() / 1000.0
}

fn frame_rate(rate: FrameRate) -> FrameRateInspection {
    FrameRateInspection {
        variable: rate.is_variable(),
        fps: rate.fps().map(rounded),
    }
}

fn stream(
    index: usize,
    info: &StreamInfo,
    selected: bool,
    left_out_by: Vec<&'static str>,
) -> VideoStreamInspection {
    let mut inspected = VideoStreamInspection {
        index,
        kind: info.kind().name(),
        codec: info.codec.name().to_string(),
        selected,
        bitrate_bps: info.bitrate_bps,
        width: None,
        height: None,
        frame_rate: None,
        rotation_degrees: None,
        color_range: None,
        hdr: None,
        sample_rate: None,
        channels: None,
        edit_list_segments: info.edit_list.len(),
        language: info.config.language.clone(),
        left_out_by,
    };
    match &info.detail {
        StreamDetail::Video(video) => {
            inspected.width = Some(video.width);
            inspected.height = Some(video.height);
            inspected.frame_rate = Some(frame_rate(video.frame_rate));
            inspected.rotation_degrees = Some(video.rotation.degrees());
            inspected.color_range = Some(video.color_range.name());
            inspected.hdr = Some(video.hdr);
        }
        StreamDetail::Audio(audio) => {
            inspected.sample_rate = Some(audio.sample_rate);
            inspected.channels = Some(audio.channels);
        }
        _ => {}
    }
    inspected
}

impl VideoInspection {
    pub fn from_info(info: &ContainerInfo) -> Self {
        let plans: Vec<_> = Container::ALL
            .into_iter()
            .filter(|target| target.writes())
            .filter_map(|target| {
                build_plan(
                    Path::new(""),
                    Path::new(""),
                    info,
                    &MuxerCaps::for_container(target),
                    &VideoOptions::default(),
                )
                .ok()
                .map(|plan| (target, plan))
            })
            .collect();
        let copied = |index: usize| plans.iter().any(|(_, plan)| plan.map[index].is_some());
        let source = Container::parse(&info.container);
        let offered = || plans.iter().filter(|(target, _)| Some(*target) != source);
        let left_out_by = |index: usize| {
            offered()
                .filter(|(_, plan)| copied(index) && plan.map[index].is_none())
                .map(|(target, _)| target.name())
                .collect()
        };
        Self {
            container: info.container.clone(),
            brand: info.brand.clone(),
            duration_seconds: info
                .duration_micros
                .map(|micros| rounded(micros as f64 / 1_000_000.0)),
            bitrate_bps: info.bitrate_bps,
            streams: info
                .streams
                .iter()
                .enumerate()
                .map(|(index, info)| stream(index, info, copied(index), left_out_by(index)))
                .collect(),
            chapter_count: info.chapters.len(),
            metadata_count: info.metadata.len(),
            remux_targets: offered().map(|(target, _)| target.name()).collect(),
        }
    }
}

pub(super) fn inspect_video(input: &Path, format: InputFormat) -> Result<Inspection, IqlebError> {
    let demuxer = engine::open_demuxer(input, &engine::VideoLimits::default())
        .map_err(|e| IqlebError::from(engine::read_failure(input, e)))?;
    let video = VideoInspection::from_info(engine::Demuxer::info(&demuxer));
    Ok(Inspection {
        video: Some(video),
        ..Inspection::empty(format, Family::Video)
    })
}
