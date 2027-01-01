mod aiff;
mod alac;
mod au;
mod bytes;
mod caf;
mod error;
mod flac;
mod formats;
mod g711;
mod limits;
mod m4a;
mod md5;
mod metadata;
mod mp3;
mod notes;
mod ogg;
mod options;
mod pcm;
mod pipeline;
mod plan;
mod raw;
mod resample;
mod stream;
mod tag_text;
mod transform;
mod vorbis;
mod wav;

unstable_use!(crate::inspect::AudioInspection);
unstable_use!(aiff::{open_aiff, AiffEncoder});
unstable_use!(alac::{AlacEncoder, AlacStreamConfig, ALAC_BIT_DEPTHS, FRAME_FRAMES});
unstable_use!(au::AuEncoder);
unstable_use!(caf::CafEncoder);
pub(crate) use error::length;
#[cfg(feature = "addons")]
pub(crate) use mp3::only_frames_and_tags;
unstable_use!(error::{AudioError, CodecError, Refusal});
pub use flac::FlacLevel;
pub(crate) use flac::{channel_mask, CHANNEL_MASK_KEY};
unstable_use!(flac::{open_flac, FlacDecoder, FlacEncoder});
unstable_use!(formats::{encoder, open_decoder, AnyDecoder, AnyEncoder});
unstable_use!(limits::{
    AudioLimits, MAX_ART_BYTES, MAX_CHANNELS, MAX_DURATION_SECONDS, MAX_OUTPUT_BYTES, MAX_TAG_BYTES,
    MAX_TOTAL_SAMPLES,
});
unstable_use!(m4a::{open_m4a, M4aDecoder});
pub use metadata::{AudioTags, CoverArt, NumberOf, TagContainer, TagField, TagReport};
unstable_use!(mp3::{open_mp3, Mp3Decoder});
unstable_use!(notes::AudioNote);
pub(crate) use ogg::{
    page_bytes as ogg_page, segments_of as ogg_segments, FIRST as OGG_FIRST, LAST as OGG_LAST,
    MAX_SEGMENTS as OGG_MAX_SEGMENTS,
};
pub use options::{AuEncoding, AudioOptions, Quality, QualityPreset};
unstable_use!(options::{EncoderCaps, QualitySupport, SampleRates});
pub use pcm::{ChannelLayout, PcmSpec, SampleFormat};
unstable_use!(pcm::{PcmChunk, CHUNK_SAMPLES, MAX_SAMPLE_RATE, MIN_SAMPLE_RATE});
pub(crate) use pipeline::Staging;
pub(crate) use plan::check_source;
unstable_use!(pipeline::{
    convert_audio, AudioProgress, AudioReport, AudioRequest, OutputSink, PcmDecoder, PcmEncoder,
});
unstable_use!(raw::RawDecoder);
pub use stream::{CodecInfo, StreamInfo};
unstable_use!(vorbis::{open_ogg_vorbis, OggVorbisDecoder});
unstable_use!(wav::{open_wav, WavEncoder});
