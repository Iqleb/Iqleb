use iqleb_core::audio::AlacStreamConfig;

mod decoder;
mod signals;

pub use decoder::{decode_packets, Cookie};
pub use signals::{encode_all, fnv, signal, Kind};

pub fn config(channels: u16, depth: u8) -> AlacStreamConfig {
    AlacStreamConfig {
        sample_rate: 44_100,
        channels,
        bit_depth: depth,
    }
}
