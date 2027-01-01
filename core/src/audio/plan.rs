use std::path::Path;

use super::error::Refusal;
use super::metadata::{AudioTags, TagReport};
use super::notes::AudioNote;
use super::options::{AudioOptions, EncoderCaps, Quality};
use super::pcm::{ChannelLayout, PcmSpec, SampleFormat};
use super::stream::StreamInfo;

#[derive(Debug, Clone)]
pub(super) struct Plan {
    pub target: PcmSpec,
    pub quality: Option<Quality>,
    pub notes: Vec<AudioNote>,
    pub tags: AudioTags,
    pub tag_report: TagReport,
    pub output_bytes: Option<u64>,
}

pub(super) fn build(
    output: &Path,
    info: &StreamInfo,
    tags: &AudioTags,
    caps: &EncoderCaps,
    options: &AudioOptions,
) -> Result<Plan, Refusal> {
    let out = output.display().to_string();
    check_quality(&out, caps, options.quality)?;
    let mut notes = Vec::new();

    let rate = target_rate(&out, info, caps, options, &mut notes)?;
    let layout = target_layout(&out, info, caps, options, &mut notes)?;
    let format = pick_format(info.spec.format, caps.formats);
    let is_float = |format| matches!(format, SampleFormat::F32 | SampleFormat::F64);
    let float_to_integer = !info.codec.lossy && is_float(info.spec.format) && !is_float(format);
    if float_to_integer || format.precision() < info.spec.format.precision() {
        notes.push(AudioNote::BitDepthReduced {
            from: info.spec.format,
            to: format,
        });
    }
    match (info.codec.lossy, caps.codec.lossy) {
        (true, true) => notes.push(AudioNote::GenerationLoss {
            from: info.codec.name,
            to: caps.codec.name,
        }),
        (false, true) => notes.push(AudioNote::LossyEncode {
            to: caps.codec.name,
        }),
        _ => {}
    }
    let (tags, tag_report) = tags.fit_to(caps.tags);
    if !tag_report.dropped.is_empty() {
        notes.push(AudioNote::TagsDropped {
            container: caps.tags.name(),
            fields: tag_report.dropped.clone(),
        });
    }

    let target = PcmSpec {
        sample_rate: rate,
        layout,
        format,
    };
    let output_bytes = info.total_frames.map(|frames| {
        let frames = u128::from(frames) * u128::from(rate) / u128::from(info.spec.sample_rate);
        u64::try_from(frames * target.frame_bytes() as u128).unwrap_or(u64::MAX)
    });
    Ok(Plan {
        target,
        quality: options.quality,
        notes,
        tags,
        tag_report,
        output_bytes,
    })
}

impl Plan {
    pub(super) fn check_losses(
        &self,
        output: &Path,
        options: &AudioOptions,
    ) -> Result<(), Refusal> {
        let losses: Vec<_> = self
            .notes
            .iter()
            .filter(|note| note.is_loss())
            .map(AudioNote::code)
            .collect();
        if options.fail_on_loss && !losses.is_empty() {
            return Err(Refusal::FidelityLoss {
                output: output.display().to_string(),
                kinds: losses.join(", "),
            });
        }
        Ok(())
    }
}

pub(crate) fn check_source(
    output: &Path,
    source: &StreamInfo,
    tags: &AudioTags,
    caps: &EncoderCaps,
    options: &AudioOptions,
) -> Result<(), Refusal> {
    build(output, source, tags, caps, options)?.check_losses(output, options)
}

fn check_quality(out: &str, caps: &EncoderCaps, quality: Option<Quality>) -> Result<(), Refusal> {
    let unsupported = |setting| Refusal::QualityUnsupported {
        output: out.to_string(),
        codec: caps.codec.name,
        setting,
    };
    match quality {
        None => Ok(()),
        Some(Quality::Preset(_)) if !caps.quality.presets => Err(unsupported("quality preset")),
        Some(Quality::Preset(_)) => Ok(()),
        Some(Quality::Bitrate(kbps)) => match caps.quality.bitrate_kbps {
            None => Err(unsupported("bitrate")),
            Some((min, max)) if !(min..=max).contains(&kbps) => Err(Refusal::BitrateRange {
                output: out.to_string(),
                kbps,
                min,
                max,
            }),
            Some(_) => Ok(()),
        },
    }
}

fn target_rate(
    out: &str,
    info: &StreamInfo,
    caps: &EncoderCaps,
    options: &AudioOptions,
    notes: &mut Vec<AudioNote>,
) -> Result<u32, Refusal> {
    let source = info.spec.sample_rate;
    let (rate, requested) = match options.sample_rate {
        Some(rate) if !caps.sample_rates.holds(rate) => {
            return Err(Refusal::TargetSampleRate {
                output: out.to_string(),
                codec: caps.codec.name,
                rate,
                held: caps.sample_rates.describe(),
            })
        }
        Some(rate) => (rate, true),
        None => (caps.sample_rates.nearest(source), false),
    };
    if rate != source {
        notes.push(AudioNote::Resampled {
            from: source,
            to: rate,
            requested,
            codec: caps.codec.name,
        });
    }
    Ok(rate)
}

fn target_layout(
    out: &str,
    info: &StreamInfo,
    caps: &EncoderCaps,
    options: &AudioOptions,
    notes: &mut Vec<AudioNote>,
) -> Result<ChannelLayout, Refusal> {
    let source = info.spec.layout;
    let refused = |to| Refusal::TargetChannels {
        output: out.to_string(),
        codec: caps.codec.name,
        from: source.channels(),
        to,
    };
    let (wanted, requested) = match options.channels {
        Some(channels) => (channels, true),
        None if source.channels() > caps.max_channels => (caps.max_channels, false),
        None => (source.channels(), false),
    };
    if wanted > caps.max_channels {
        return Err(refused(wanted));
    }
    if wanted == source.channels() {
        return Ok(source);
    }
    let layout = ChannelLayout::new(wanted).ok_or_else(|| refused(wanted))?;
    let remixable = matches!((source.channels(), wanted), (1, 2) | (2, 1));
    if !remixable {
        return Err(refused(wanted));
    }
    notes.push(AudioNote::Remixed {
        from: source,
        to: layout,
        requested,
        codec: caps.codec.name,
    });
    Ok(layout)
}

fn pick_format(source: SampleFormat, held: &[SampleFormat]) -> SampleFormat {
    if held.is_empty() || held.contains(&source) {
        return source;
    }
    held.iter()
        .copied()
        .filter(|format| format.precision() >= source.precision())
        .min_by_key(|format| format.precision())
        .or_else(|| held.iter().copied().max_by_key(|format| format.precision()))
        .unwrap_or(source)
}
