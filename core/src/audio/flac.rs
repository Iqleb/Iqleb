mod bits;
mod decode;
mod encode;

pub(super) use decode::flac_decoder;
pub(crate) use decode::{channel_mask, CHANNEL_MASK_KEY};
pub use decode::{open_flac, FlacDecoder};
pub(super) use decode::{picture, vorbis_tags};
pub use encode::{FlacEncoder, FlacLevel};

pub(super) const FIXED: [&[i64]; 5] = [&[], &[1], &[2, -1], &[3, -3, 1], &[4, -6, 4, -1]];
