mod decode;
mod frame;
pub(super) mod id3;
#[cfg(feature = "addons")]
mod layout;

pub use decode::{open_mp3, Mp3Decoder};
pub(super) use decode::{open_mp3_packets, PacketTable};
pub(super) use id3::numbered_genre;
#[cfg(feature = "addons")]
pub(crate) use layout::only_frames_and_tags;
