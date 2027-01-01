mod audio_file;
mod bmff;
mod codec_config;
mod container;
mod disk;
mod error;
mod language;
mod limits;
mod matroska;
mod mpeg;
mod notes;
mod packet;
mod pipeline;
mod plan;
mod position_captions;
mod preview;
mod private_tags;
mod queue;
mod route;
mod stream;
mod timestamp;

pub use crate::inspect::{FrameRateInspection, VideoStreamInspection};
unstable_use!(crate::inspect::VideoInspection);
unstable_use!(audio_file::{AudioFile, AudioFileMuxer});
unstable_use!(bmff::{BmffDemuxer, BmffMuxer});
unstable_use!(codec_config::codec_delay);
unstable_use!(container::Container);
unstable_use!(disk::SystemDiskSpace);
unstable_use!(error::{CodecError, Refusal, StructureLimit, TimestampFault, VideoError});
unstable_use!(limits::{
    StructureGuard, VideoLimits, MAX_CHANNELS, MAX_DURATION_SECONDS, MAX_OUTPUT_BYTES,
});
unstable_use!(matroska::{MatroskaDemuxer, MatroskaMuxer});
unstable_use!(mpeg::{PsDemuxer, TsDemuxer});
unstable_use!(notes::{Damage, Dropped, StreamRef, VideoNote});
unstable_use!(packet::Packet);
unstable_use!(pipeline::{
    convert_video, planned_output_bytes, read_failure, Demuxer, DiskSpace, MuxSink, Muxer,
    UnknownDiskSpace, VideoProgress, VideoReport, VideoRequest,
});
pub use plan::VideoSelection;
unstable_use!(plan::{describe, MuxerCaps, Plan, PlanDescription, VideoOptions});
pub(crate) use audio_file::{coded_sound, CodedSound};
pub(crate) use plan::{build as build_plan, choose_audio_stream};
pub(crate) use preview::check_remux;
unstable_use!(preview::{preview, preview_remux, warnings, VideoPreview, VideoWarning, LARGE_FILE_BYTES});
unstable_use!(queue::{PacketQueue, QueueFull});
unstable_use!(route::{muxer_for, open_demuxer, SourceDemuxer, TargetMuxer});
pub(crate) use private_tags::carried_tags;
pub use stream::{
    AudioParams, Chapter, Codec, ColorRange, ContainerInfo, EditSegment, FrameRate, Hdr,
    MasteringDisplay, Rotation, StreamConfig, StreamDetail, StreamInfo, StreamKind, VideoParams,
};
pub use timestamp::Timebase;
unstable_use!(timestamp::rescale);
