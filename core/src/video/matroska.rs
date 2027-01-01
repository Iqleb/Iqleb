mod codecs;
mod ebml;
mod frame_samples;
mod read;
mod write;

pub(super) use frame_samples::VorbisBlocks;
pub use read::MatroskaDemuxer;
pub(super) use write::check_edit_lists;
pub use write::MatroskaMuxer;
