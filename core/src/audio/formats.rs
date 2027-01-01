use std::path::Path;

use iqleb_formats::{InputFormat, OutputFormat};

use super::aiff::{open_aiff, AiffEncoder};
use super::au::{open_au, AuEncoder};
use super::caf::{open_caf, CafAlacDecoder, CafEncoder};
use super::error::CodecError;
use super::flac::{open_flac, FlacDecoder, FlacEncoder};
use super::m4a::{open_m4a, M4aDecoder, M4aEncoder};
use super::metadata::AudioTags;
use super::mp3::{open_mp3, Mp3Decoder};
use super::options::{AudioOptions, EncoderCaps, Quality};
use super::pcm::{ChannelLayout, PcmChunk, PcmSpec};
use super::pipeline::{OutputSink, PcmDecoder, PcmEncoder};
use super::raw::RawDecoder;
use super::stream::StreamInfo;
use super::vorbis::{open_ogg_vorbis, OggVorbisDecoder};
use super::wav::{open_wav, WavEncoder};

pub enum AnyDecoder {
    Raw(Box<RawDecoder>),
    Flac(Box<FlacDecoder>),
    Mp3(Box<Mp3Decoder>),
    Vorbis(Box<OggVorbisDecoder>),
    M4a(Box<M4aDecoder>),
    CafAlac(Box<CafAlacDecoder>),
}

impl PcmDecoder for AnyDecoder {
    fn info(&self) -> &StreamInfo {
        match self {
            Self::Raw(decoder) => decoder.info(),
            Self::Flac(decoder) => decoder.info(),
            Self::Mp3(decoder) => decoder.info(),
            Self::Vorbis(decoder) => decoder.info(),
            Self::M4a(decoder) => decoder.info(),
            Self::CafAlac(decoder) => decoder.info(),
        }
    }

    fn tags(&self) -> &AudioTags {
        match self {
            Self::Raw(decoder) => decoder.tags(),
            Self::Flac(decoder) => decoder.tags(),
            Self::Mp3(decoder) => decoder.tags(),
            Self::Vorbis(decoder) => decoder.tags(),
            Self::M4a(decoder) => decoder.tags(),
            Self::CafAlac(decoder) => decoder.tags(),
        }
    }

    fn next_chunk(&mut self, max_frames: usize) -> Result<Option<PcmChunk>, CodecError> {
        match self {
            Self::Raw(decoder) => decoder.next_chunk(max_frames),
            Self::Flac(decoder) => decoder.next_chunk(max_frames),
            Self::Mp3(decoder) => decoder.next_chunk(max_frames),
            Self::Vorbis(decoder) => decoder.next_chunk(max_frames),
            Self::M4a(decoder) => decoder.next_chunk(max_frames),
            Self::CafAlac(decoder) => decoder.next_chunk(max_frames),
        }
    }

    fn advance(&mut self) -> Result<bool, CodecError> {
        match self {
            Self::M4a(decoder) => decoder.advance(),
            _ => Ok(false),
        }
    }

    fn damaged_frames(&self) -> u64 {
        match self {
            Self::Raw(decoder) => decoder.damaged_frames(),
            Self::Flac(decoder) => decoder.damaged_frames(),
            Self::Mp3(decoder) => decoder.damaged_frames(),
            Self::Vorbis(decoder) => decoder.damaged_frames(),
            Self::M4a(decoder) => decoder.damaged_frames(),
            Self::CafAlac(decoder) => decoder.damaged_frames(),
        }
    }

    fn end_missing(&self) -> bool {
        matches!(self, Self::Vorbis(decoder) if decoder.end_missing())
    }

    fn has_trailing_data(&mut self) -> bool {
        match self {
            Self::Flac(decoder) => decoder.has_trailing_data(),
            _ => false,
        }
    }

    fn working_set_bytes(&self) -> usize {
        match self {
            Self::Raw(decoder) => decoder.working_set_bytes(),
            Self::Flac(decoder) => decoder.working_set_bytes(),
            Self::Mp3(decoder) => decoder.working_set_bytes(),
            Self::Vorbis(decoder) => decoder.working_set_bytes(),
            Self::M4a(decoder) => decoder.working_set_bytes(),
            Self::CafAlac(decoder) => decoder.working_set_bytes(),
        }
    }
}

pub enum AnyEncoder {
    Wav(WavEncoder),
    Aiff(AiffEncoder),
    Au(AuEncoder),
    Caf(CafEncoder),
    Flac(Box<FlacEncoder>),
    M4a(Box<M4aEncoder>),
}

impl PcmEncoder for AnyEncoder {
    fn caps(&self) -> &EncoderCaps {
        match self {
            Self::Wav(encoder) => encoder.caps(),
            Self::Aiff(encoder) => encoder.caps(),
            Self::Au(encoder) => encoder.caps(),
            Self::Caf(encoder) => encoder.caps(),
            Self::Flac(encoder) => encoder.caps(),
            Self::M4a(encoder) => encoder.caps(),
        }
    }

    fn held_layout(&self, wanted: ChannelLayout) -> ChannelLayout {
        match self {
            Self::Wav(encoder) => encoder.held_layout(wanted),
            Self::Aiff(encoder) => encoder.held_layout(wanted),
            Self::Au(encoder) => encoder.held_layout(wanted),
            Self::Caf(encoder) => encoder.held_layout(wanted),
            Self::Flac(encoder) => encoder.held_layout(wanted),
            Self::M4a(encoder) => encoder.held_layout(wanted),
        }
    }

    fn holds_speakers(&self, layout: ChannelLayout) -> bool {
        match self {
            Self::Wav(encoder) => encoder.holds_speakers(layout),
            Self::Aiff(encoder) => encoder.holds_speakers(layout),
            Self::Au(encoder) => encoder.holds_speakers(layout),
            Self::Caf(encoder) => encoder.holds_speakers(layout),
            Self::Flac(encoder) => encoder.holds_speakers(layout),
            Self::M4a(encoder) => encoder.holds_speakers(layout),
        }
    }

    fn begin(
        &mut self,
        sink: &mut dyn OutputSink,
        spec: &PcmSpec,
        quality: Option<Quality>,
        tags: &AudioTags,
    ) -> Result<(), CodecError> {
        match self {
            Self::Wav(encoder) => encoder.begin(sink, spec, quality, tags),
            Self::Aiff(encoder) => encoder.begin(sink, spec, quality, tags),
            Self::Au(encoder) => encoder.begin(sink, spec, quality, tags),
            Self::Caf(encoder) => encoder.begin(sink, spec, quality, tags),
            Self::Flac(encoder) => encoder.begin(sink, spec, quality, tags),
            Self::M4a(encoder) => encoder.begin(sink, spec, quality, tags),
        }
    }

    fn write(&mut self, sink: &mut dyn OutputSink, chunk: &PcmChunk) -> Result<(), CodecError> {
        match self {
            Self::Wav(encoder) => encoder.write(sink, chunk),
            Self::Aiff(encoder) => encoder.write(sink, chunk),
            Self::Au(encoder) => encoder.write(sink, chunk),
            Self::Caf(encoder) => encoder.write(sink, chunk),
            Self::Flac(encoder) => encoder.write(sink, chunk),
            Self::M4a(encoder) => encoder.write(sink, chunk),
        }
    }

    fn finish(&mut self, sink: &mut dyn OutputSink) -> Result<(), CodecError> {
        match self {
            Self::Wav(encoder) => encoder.finish(sink),
            Self::Aiff(encoder) => encoder.finish(sink),
            Self::Au(encoder) => encoder.finish(sink),
            Self::Caf(encoder) => encoder.finish(sink),
            Self::Flac(encoder) => encoder.finish(sink),
            Self::M4a(encoder) => encoder.finish(sink),
        }
    }

    fn working_set_bytes(&self) -> usize {
        match self {
            Self::Wav(encoder) => encoder.working_set_bytes(),
            Self::Aiff(encoder) => encoder.working_set_bytes(),
            Self::Au(encoder) => encoder.working_set_bytes(),
            Self::Caf(encoder) => encoder.working_set_bytes(),
            Self::Flac(encoder) => encoder.working_set_bytes(),
            Self::M4a(encoder) => encoder.working_set_bytes(),
        }
    }
}

pub fn open_decoder(format: InputFormat, path: &Path) -> Result<AnyDecoder, CodecError> {
    match format {
        InputFormat::Wav => open_wav(path).map(|decoder| AnyDecoder::Raw(Box::new(decoder))),
        InputFormat::Aiff => open_aiff(path).map(|decoder| AnyDecoder::Raw(Box::new(decoder))),
        InputFormat::Flac => open_flac(path).map(|decoder| AnyDecoder::Flac(Box::new(decoder))),
        InputFormat::Mp3 => open_mp3(path).map(|decoder| AnyDecoder::Mp3(Box::new(decoder))),
        InputFormat::OggVorbis => {
            open_ogg_vorbis(path).map(|decoder| AnyDecoder::Vorbis(Box::new(decoder)))
        }
        InputFormat::M4a => open_m4a(path).map(|decoder| AnyDecoder::M4a(Box::new(decoder))),
        InputFormat::Au => open_au(path).map(|decoder| AnyDecoder::Raw(Box::new(decoder))),
        InputFormat::Caf => open_caf(path),
        other => Err(CodecError::Unsupported(format!(
            "{other} is not an audio format"
        ))),
    }
}

pub fn encoder(format: OutputFormat, options: &AudioOptions) -> Option<AnyEncoder> {
    match format {
        OutputFormat::Wav => Some(AnyEncoder::Wav(WavEncoder::default())),
        OutputFormat::Aiff => Some(AnyEncoder::Aiff(AiffEncoder::default())),
        OutputFormat::Au => Some(AnyEncoder::Au(AuEncoder::new(
            options.au_encoding.unwrap_or_default(),
        ))),
        OutputFormat::Caf => Some(AnyEncoder::Caf(CafEncoder::default())),
        OutputFormat::Flac => Some(AnyEncoder::Flac(Box::new(FlacEncoder::new(
            options.flac_level.unwrap_or_default(),
        )))),
        OutputFormat::M4a => Some(AnyEncoder::M4a(Box::default())),
        _ => None,
    }
}
