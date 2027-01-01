use std::path::Path;

use serde::Serialize;

use iqleb_core::audio::AudioOptions;
use iqleb_core::video::{
    self, Container, PlanDescription, StreamRef, SystemDiskSpace, VideoError, VideoOptions,
    VideoWarning,
};
use iqleb_core::{ConvertOptions, Family, ImageOptions, IqlebError, OutputFormat};

use crate::commands::options::{parse_output_format, AudioArgs, VideoArgs};
use crate::error::{internal_error, AppError};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts-export", ts(rename_all = "camelCase"))]
pub(crate) struct PlannedStream {
    index: usize,
    kind: &'static str,
    codec: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts-export", ts(rename_all = "camelCase"))]
pub(crate) struct VideoPlanWarning {
    code: &'static str,
    bytes: Option<u64>,
    available: Option<u64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts-export", ts(rename_all = "camelCase"))]
pub(crate) struct VideoPlan {
    outcome: &'static str,
    target: String,
    tier: Option<&'static str>,
    copies: Vec<PlannedStream>,
    left_out: Vec<PlannedStream>,
    chapters: usize,
    metadata: usize,
    refusal: Option<AppError>,
    warnings: Vec<VideoPlanWarning>,
}

fn stream(stream: StreamRef) -> PlannedStream {
    PlannedStream {
        index: stream.index,
        kind: stream.kind.name(),
        codec: stream.codec,
    }
}

fn warning(warning: &VideoWarning) -> VideoPlanWarning {
    let (bytes, available) = match *warning {
        VideoWarning::LargeFile { bytes } => (Some(bytes), None),
        VideoWarning::LowDisk { needed, available } => (Some(needed), Some(available)),
    };
    VideoPlanWarning {
        code: warning.code(),
        bytes,
        available,
    }
}

fn without_streams(
    outcome: &'static str,
    target: &str,
    refusal: Option<IqlebError>,
    warnings: Vec<VideoPlanWarning>,
) -> VideoPlan {
    VideoPlan {
        outcome,
        target: target.to_string(),
        tier: None,
        copies: Vec::new(),
        left_out: Vec::new(),
        chapters: 0,
        metadata: 0,
        refusal: refusal.map(AppError::from),
        warnings,
    }
}

pub(crate) fn plan_sound(input: &Path, options: &ConvertOptions) -> Result<VideoPlan, IqlebError> {
    let output =
        Path::new(input.file_name().unwrap_or_default()).with_extension(options.to.extension());
    let (outcome, refusal) = match iqleb_core::check_video_to_audio(input, &output, options) {
        Ok(()) => ("convert", None),
        Err(error @ (IqlebError::VideoRefused { .. } | IqlebError::AudioRefused { .. })) => {
            ("refuse", Some(error))
        }
        Err(error) => return Err(error),
    };
    Ok(without_streams(
        outcome,
        options.to.token(),
        refusal,
        Vec::new(),
    ))
}

pub(crate) fn plan(
    input: &Path,
    target: Container,
    selection: VideoArgs,
    strip_metadata: bool,
) -> Result<VideoPlan, IqlebError> {
    let output = input.with_extension(target.name());
    let options = VideoOptions {
        selection: selection.into_selection(),
        strip_metadata,
        ..VideoOptions::default()
    };
    let preview = video::preview(input, &output, target, &options, &SystemDiskSpace)?;
    let warnings = preview.warnings.iter().map(warning).collect();
    Ok(match preview.description {
        PlanDescription::Remux {
            target,
            tier,
            kept,
            left_out,
            chapters,
            metadata,
            ..
        } => VideoPlan {
            outcome: "remux",
            target,
            tier: Some(tier.token()),
            copies: kept.into_iter().map(stream).collect(),
            left_out: left_out.into_iter().map(stream).collect(),
            chapters,
            metadata,
            refusal: None,
            warnings,
        },
        PlanDescription::Refuse(refusal) => without_streams(
            "refuse",
            target.label(),
            Some(VideoError::from(refusal).into()),
            warnings,
        ),
    })
}

fn sound_options(
    to: OutputFormat,
    video: VideoArgs,
    audio: AudioOptions,
    strip_metadata: bool,
) -> ConvertOptions {
    ConvertOptions {
        to,
        video: video.into_selection(),
        audio,
        image: ImageOptions::default().with_strip_metadata(strip_metadata),
        ..ConvertOptions::default()
    }
}

#[tauri::command]
pub(crate) async fn plan_video(
    input: String,
    to: String,
    video: Option<VideoArgs>,
    audio: Option<AudioArgs>,
    strip_metadata: bool,
) -> Result<VideoPlan, AppError> {
    let to = parse_output_format(&to)?;
    let video = video.unwrap_or_default();
    let audio = audio.unwrap_or_default().into_options()?;
    tauri::async_runtime::spawn_blocking(move || {
        let path = Path::new(&input);
        crate::inputs::ensure_single_input(path)?;
        if to.family() == Family::Audio {
            let options = sound_options(to, video, audio, strip_metadata);
            return plan_sound(path, &options).map_err(AppError::from);
        }
        let target = Container::for_output(to)
            .ok_or_else(|| internal_error(format!("'{to}' is not a video container")))?;
        plan(path, target, video, strip_metadata).map_err(AppError::from)
    })
    .await
    .map_err(internal_error)?
}

#[cfg(test)]
mod tests;
