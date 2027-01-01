use super::super::pcm::{ChannelLayout, SampleFormat};

pub(in super::super) fn format_of(depth: u8) -> SampleFormat {
    match depth {
        16 => SampleFormat::S16,
        32 => SampleFormat::S32,
        _ => SampleFormat::S24,
    }
}

pub(in super::super) fn pack_samples(depth: u8, samples: &[i32], data: &mut Vec<u8>) {
    match depth {
        16 => samples
            .iter()
            .for_each(|value| data.extend((*value as i16).to_le_bytes())),
        20 => samples
            .iter()
            .for_each(|value| data.extend(&(value << 4).to_le_bytes()[..3])),
        24 => samples
            .iter()
            .for_each(|value| data.extend(&value.to_le_bytes()[..3])),
        _ => samples
            .iter()
            .for_each(|value| data.extend(value.to_le_bytes())),
    }
}

pub(in super::super) fn alac_layout(channels: u8) -> ChannelLayout {
    match channels {
        4 => ChannelLayout::CENTRE_FOUR,
        8 => ChannelLayout::SEVEN_ONE_FRONT,
        _ => ChannelLayout::new(u16::from(channels)).expect("one to eight channels"),
    }
}
