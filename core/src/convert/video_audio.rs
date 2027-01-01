use std::path::Path;

use crate::audio::{
    self, AnyDecoder, AudioError, AudioLimits, AudioOptions, AudioRequest, AudioTags,
    ChannelLayout, CodecError as AudioCodecError, CodecInfo, PcmChunk, PcmDecoder, PcmEncoder,
    PcmSpec, SampleFormat, StreamInfo,
};
use crate::cancel::ConversionCancellation;
use crate::format::{allowed_outputs, InputFormat, OutputFormat};
use crate::note::{split_notes, Note};
use crate::progress::Progress;
use crate::video::{
    self, AudioFile, AudioFileMuxer, BmffMuxer, Codec, CodedSound, ContainerInfo, Muxer, MuxerCaps,
    Refusal, SystemDiskSpace, VideoError, VideoLimits, VideoNote, VideoOptions, VideoRequest,
    VideoSelection,
};
use crate::{Detail, IqlebError};

use super::video::{brand_note, progress_of};
use super::{check_output_compression, ConvertOptions, ConvertReport, OnExisting, TempOutput};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Copy(OutputFormat),
    Decode(InputFormat),
}

const MODEL_FIELDS: [&str; 7] = [
    "title",
    "artist",
    "album",
    "album_artist",
    "date",
    "genre",
    "comment",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RouteError {
    NotCarried,
    ReencodeUnavailable(&'static str),
    CodecUnavailable(&'static str),
}

fn route(
    stream: &video::StreamInfo,
    to: OutputFormat,
    reencodes: bool,
) -> Result<Mode, RouteError> {
    let copies = |target: OutputFormat| to == target && !reencodes;
    match &stream.codec {
        Codec::Aac if copies(OutputFormat::M4a) => Ok(Mode::Copy(to)),
        Codec::Aac if to == OutputFormat::M4a => Err(RouteError::ReencodeUnavailable(
            "Iqleb has no AAC decoder, so a change of rate, channels or quality cannot apply",
        )),
        Codec::Aac => Err(RouteError::NotCarried),
        Codec::Alac if copies(OutputFormat::M4a) => Ok(Mode::Copy(to)),
        Codec::Alac => Ok(Mode::Decode(InputFormat::M4a)),
        Codec::Flac if copies(OutputFormat::Flac) => Ok(Mode::Copy(to)),
        Codec::Flac => Ok(Mode::Decode(InputFormat::Flac)),
        Codec::Mp3 => Ok(Mode::Decode(InputFormat::Mp3)),
        Codec::Vorbis if video::coded_sound(stream).is_some_and(|sound| sound.channels > 2) => Err(
            RouteError::CodecUnavailable("Iqleb decodes mono and stereo Vorbis only"),
        ),
        Codec::Vorbis => Ok(Mode::Decode(InputFormat::OggVorbis)),
        Codec::Opus => Err(RouteError::CodecUnavailable("Iqleb has no Opus decoder")),
        _ => Err(RouteError::CodecUnavailable("Iqleb has no decoder for it")),
    }
}

fn model_tags(info: &ContainerInfo) -> AudioTags {
    let text = |name: &str| {
        info.metadata
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.clone())
    };
    AudioTags {
        title: text("title"),
        artist: text("artist"),
        album: text("album"),
        album_artist: text("album_artist"),
        year: text("date").and_then(|date| date.get(..4)?.parse().ok()),
        genre: text("genre"),
        comment: text("comment"),
        ..AudioTags::default()
    }
}

struct Tagged {
    inner: AnyDecoder,
    tags: AudioTags,
}

impl PcmDecoder for Tagged {
    fn info(&self) -> &StreamInfo {
        self.inner.info()
    }

    fn tags(&self) -> &AudioTags {
        &self.tags
    }

    fn next_chunk(&mut self, max_frames: usize) -> Result<Option<PcmChunk>, AudioCodecError> {
        self.inner.next_chunk(max_frames)
    }

    fn advance(&mut self) -> Result<bool, AudioCodecError> {
        self.inner.advance()
    }

    fn working_set_bytes(&self) -> usize {
        self.inner.working_set_bytes()
    }

    fn damaged_frames(&self) -> u64 {
        self.inner.damaged_frames()
    }
}

fn target_label(to: OutputFormat) -> &'static str {
    match to {
        OutputFormat::Wav => "WAV",
        OutputFormat::Aiff => "AIFF",
        OutputFormat::Flac => "FLAC",
        OutputFormat::M4a => "M4A",
        OutputFormat::Caf => "CAF",
        _ => "AU",
    }
}

fn video_request<'a>(
    input: &'a Path,
    output: &'a Path,
    options: &'a VideoOptions,
    limits: &'a VideoLimits,
    on_existing: OnExisting,
    cancellation: &'a ConversionCancellation,
) -> VideoRequest<'a> {
    VideoRequest {
        input,
        output,
        options,
        limits,
        on_existing,
        cancellation,
        disk: &SystemDiskSpace,
    }
}

fn extract<M: Muxer>(
    request: &VideoRequest<'_>,
    demuxer: &mut video::SourceDemuxer,
    muxer: &mut M,
    mut progress: impl FnMut(video::VideoProgress),
) -> Result<video::VideoReport, IqlebError> {
    video::convert_video(request, demuxer, muxer, &mut progress).map_err(IqlebError::from)
}

fn audio_file(mode: Mode) -> Option<AudioFile> {
    match mode {
        Mode::Copy(OutputFormat::M4a) | Mode::Decode(InputFormat::M4a) => None,
        Mode::Copy(_) | Mode::Decode(InputFormat::Flac) => Some(AudioFile::Flac),
        Mode::Decode(InputFormat::Mp3) => Some(AudioFile::Mp3),
        Mode::Decode(_) => Some(AudioFile::OggVorbis),
    }
}

fn stage(
    request: &VideoRequest<'_>,
    demuxer: &mut video::SourceDemuxer,
    mode: Mode,
    progress: impl FnMut(video::VideoProgress),
) -> Result<video::VideoReport, IqlebError> {
    match audio_file(mode) {
        None => extract(request, demuxer, &mut BmffMuxer::m4a(), progress),
        Some(kind) => extract(request, demuxer, &mut AudioFileMuxer::new(kind), progress),
    }
}

struct AudioPlan {
    index: usize,
    codec: Codec,
    mode: Mode,
    unmapped: Option<VideoNote>,
}

fn mode_caps(mode: Mode) -> MuxerCaps {
    match audio_file(mode) {
        None => BmffMuxer::m4a().caps().clone(),
        Some(kind) => AudioFileMuxer::new(kind).caps().clone(),
    }
}

fn source_info(demuxer: &video::SourceDemuxer, options: &ConvertOptions) -> ContainerInfo {
    let mut info = video::Demuxer::info(demuxer).clone();
    info.metadata = video::carried_tags(&info.metadata, options.image.strip_metadata());
    info
}

fn video_options(options: &ConvertOptions, index: usize) -> VideoOptions {
    VideoOptions {
        fail_on_loss: options.fail_on_loss,
        selection: VideoSelection {
            video_stream: None,
            audio_stream: Some(index),
        },
        strip_metadata: options.image.strip_metadata(),
    }
}

fn plan_audio(
    input: &Path,
    output: &Path,
    info: &ContainerInfo,
    limits: &VideoLimits,
    options: &ConvertOptions,
) -> Result<AudioPlan, Refusal> {
    let index = video::choose_audio_stream(input, info, options.video.audio_stream)?;
    let codec = info.streams[index].codec.clone();
    let audio = &options.audio;
    let reencodes = audio.sample_rate.is_some()
        || audio.channels.is_some()
        || audio.quality.is_some()
        || (options.to == OutputFormat::Flac && audio.flac_level.is_some());
    let mode = route(&info.streams[index], options.to, reencodes).map_err(|error| match error {
        RouteError::NotCarried => Refusal::CodecNotCarried {
            output: output.display().to_string(),
            container: target_label(options.to).to_string(),
            codec: codec.name().to_string(),
        },
        RouteError::ReencodeUnavailable(reason) => Refusal::AudioReencodeUnavailable {
            path: input.display().to_string(),
            codec: codec.name().to_string(),
            target: target_label(options.to).to_string(),
            reason,
        },
        RouteError::CodecUnavailable(reason) => Refusal::AudioCodecUnavailable {
            path: input.display().to_string(),
            codec: codec.name().to_string(),
            target: target_label(options.to).to_string(),
            reason,
        },
    })?;
    limits.check_declared(input, info)?;
    video::build_plan(
        input,
        output,
        info,
        &mode_caps(mode),
        &video_options(options, index),
    )?;
    let count = info
        .metadata
        .iter()
        .filter(|(key, _)| !MODEL_FIELDS.contains(&key.as_str()))
        .count();
    let unmapped =
        (matches!(mode, Mode::Decode(_)) && count > 0).then(|| VideoNote::MetadataDropped {
            count,
            container: target_label(options.to).to_string(),
        });
    if let Some(note) = unmapped.as_ref().filter(|_| options.fail_on_loss) {
        return Err(Refusal::FidelityLoss {
            output: output.display().to_string(),
            kinds: note.code().to_string(),
        });
    }
    Ok(AudioPlan {
        index,
        codec,
        mode,
        unmapped,
    })
}

fn decoded_info(sound: CodedSound) -> Option<StreamInfo> {
    let format = match sound.lossless_bits {
        None => SampleFormat::F32,
        Some(..=8) => SampleFormat::U8,
        Some(9..=16) => SampleFormat::S16,
        Some(17..=24) => SampleFormat::S24,
        Some(_) => SampleFormat::S32,
    };
    Some(StreamInfo {
        container: "",
        codec: CodecInfo {
            name: "",
            lossy: sound.lossless_bits.is_none(),
        },
        spec: PcmSpec {
            sample_rate: sound.sample_rate,
            layout: ChannelLayout::new(sound.channels)?,
            format,
        },
        total_frames: None,
        bit_depth: None,
        bitrate_bps: None,
    })
}

pub fn check_video_to_audio(
    input: &Path,
    output: &Path,
    options: &ConvertOptions,
) -> Result<(), IqlebError> {
    check_output_compression(output, options.to)?;
    let limits = VideoLimits::default();
    let demuxer = video::open_demuxer(input, &limits)
        .map_err(|e| IqlebError::from(video::read_failure(input, e)))?;
    let info = source_info(&demuxer, options);
    let plan = plan_audio(input, output, &info, &limits, options)
        .map_err(|refusal| IqlebError::from(VideoError::from(refusal)))?;
    let sound = video::coded_sound(&info.streams[plan.index]).and_then(decoded_info);
    let encoder = audio::encoder(options.to, &options.audio);
    if let (Mode::Decode(_), Some(sound), Some(encoder)) = (plan.mode, sound, encoder) {
        let settings = AudioOptions {
            fail_on_loss: options.fail_on_loss,
            ..options.audio
        };
        audio::check_source(
            output,
            &sound,
            &model_tags(&info),
            encoder.caps(),
            &settings,
        )
        .map_err(|refusal| IqlebError::from(AudioError::from(refusal)))?;
    }
    Ok(())
}

pub(super) fn convert_video_to_audio(
    input: &Path,
    output: &Path,
    format: InputFormat,
    options: &ConvertOptions,
    on_existing: OnExisting,
    cancellation: &ConversionCancellation,
    mut progress: impl FnMut(Progress),
) -> Result<ConvertReport, IqlebError> {
    let unsupported = || IqlebError::UnsupportedConversion {
        from: format,
        to: options.to,
    };
    if !allowed_outputs(format).contains(&options.to) {
        return Err(unsupported());
    }
    check_output_compression(output, options.to)?;
    let input_bytes = std::fs::metadata(input)
        .map_err(|e| IqlebError::io(input, e))?
        .len();
    let limits = VideoLimits::default();
    let mut demuxer = video::open_demuxer(input, &limits)
        .map_err(|e| IqlebError::from(video::read_failure(input, e)))?;
    let info = source_info(&demuxer, options);
    let AudioPlan {
        index,
        codec,
        mode,
        unmapped,
    } = plan_audio(input, output, &info, &limits, options)
        .map_err(|refusal| IqlebError::from(VideoError::from(refusal)))?;
    let video_options = video_options(options, index);
    let request_on = |output, on_existing| {
        video_request(
            input,
            output,
            &video_options,
            &limits,
            on_existing,
            cancellation,
        )
    };
    let request = |output| request_on(output, on_existing);
    let brand_note = brand_note(format, &info);
    let finish = |notes: Vec<Note>, report_output: u64| {
        let brand_note = brand_note
            .iter()
            .map(|note| Note::new(note.sentence(), note.detail()));
        let (notes, note_details) = split_notes(brand_note.chain(notes));
        ConvertReport {
            sheets: Vec::new(),
            rows: 0,
            input_bytes,
            output_bytes: report_output,
            notes,
            note_details,
            document: None,
            verification: None,
            image: None,
        }
    };
    let video_notes = |notes: &[VideoNote]| -> Vec<Note> {
        notes
            .iter()
            .map(|note| Note::new(note.sentence(), note.detail()))
            .collect()
    };
    if matches!(mode, Mode::Copy(_)) {
        let report = stage(&request(output), &mut demuxer, mode, |s| {
            progress(progress_of(s, input_bytes));
        })?;
        let mut notes = report.notes.clone();
        notes.insert(
            0,
            VideoNote::AudioCopied {
                codec: codec.name().to_string(),
                target: target_label(options.to).to_string(),
            },
        );
        return Ok(finish(video_notes(&notes), report.output_bytes));
    }
    let Mode::Decode(staged_format) = mode else {
        return Err(unsupported());
    };
    let staged = TempOutput::reserve(output).map_err(|e| IqlebError::write_error(output, e))?;
    staged.unhold();
    let report = stage(
        &request_on(staged.path(), OnExisting::Replace),
        &mut demuxer,
        mode,
        |s| {
            let mut half = progress_of(s, input_bytes);
            half.bytes_read = half.bytes_read.map(|read| read / 2);
            progress(half);
        },
    )?;
    let mut notes = video_notes(&[VideoNote::AudioReencoded {
        codec: codec.name().to_string(),
        target: target_label(options.to).to_string(),
    }]);
    notes.extend(video_notes(&report.notes));
    notes.extend(unmapped.map(|note| Note::new(note.sentence(), note.detail())));
    let mut decoder = Tagged {
        inner: audio::open_decoder(staged_format, staged.path()).map_err(|e| match e {
            AudioCodecError::Io(error) => IqlebError::io(input, error),
            AudioCodecError::Damaged(message) | AudioCodecError::Unsupported(message) => {
                IqlebError::read_ours(input, message, Detail::media_refused)
            }
            refused @ AudioCodecError::Refused(_) => {
                IqlebError::read_ours(input, refused.to_string(), Detail::media_refused)
            }
        })?,
        tags: model_tags(&info),
    };
    let mut encoder = audio::encoder(options.to, &options.audio).ok_or_else(unsupported)?;
    let audio_options = AudioOptions {
        fail_on_loss: options.fail_on_loss,
        ..options.audio
    };
    let audio_request = AudioRequest {
        input: staged.path(),
        output,
        options: &audio_options,
        limits: &AudioLimits::default(),
        on_existing,
        cancellation,
    };
    let converted = audio::convert_audio(&audio_request, &mut decoder, &mut encoder, |s| {
        let mut half = progress_of_audio(s, input_bytes);
        half.bytes_read = half.bytes_read.map(|read| input_bytes / 2 + read / 2);
        progress(half);
    })?;
    notes.extend(
        converted
            .notes
            .iter()
            .map(|note| Note::new(note.text(), note.detail())),
    );
    Ok(finish(notes, converted.output_bytes))
}

fn progress_of_audio(snapshot: audio::AudioProgress, input_bytes: u64) -> Progress {
    Progress {
        rows: 0,
        bytes_read: Some(
            snapshot
                .fraction()
                .map_or(0, |fraction| (fraction * input_bytes as f64) as u64),
        ),
        total_bytes: input_bytes,
        total_rows: None,
    }
}

#[cfg(test)]
mod tests;
