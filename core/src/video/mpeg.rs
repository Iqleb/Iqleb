mod annexb;
mod audio;
mod bits;
mod clock;
mod frames;
mod kinds;
mod mpeg2;
mod pes;
mod ps;
mod psi;
mod range;
mod session;
mod source;
mod track;
mod ts;

#[cfg(test)]
mod tests;

use super::stream::Codec;
pub use ps::PsDemuxer;
pub(super) use range::full_range;
pub use ts::TsDemuxer;

pub(super) fn is_transport_stream(head: &[u8]) -> bool {
    iqleb_formats::transport_stream_layout(head).is_some()
}

pub(super) fn is_program_stream(head: &[u8]) -> bool {
    ps::detect(head)
}

impl audio::MpaInfo {
    fn codec(self) -> Codec {
        match self.layer {
            2 => Codec::Mp2,
            3 => Codec::Mp3,
            _ => Codec::Other("MPEG audio layer I".to_string()),
        }
    }
}

pub(super) fn mpeg_audio_codec(header: &[u8]) -> Option<Codec> {
    match audio::mpeg_audio(header) {
        frames::Probe::Frame { info, .. } => Some(info.codec()),
        _ => None,
    }
}

pub(super) fn ac3_config(frame: &[u8]) -> Option<Vec<u8>> {
    match audio::ac3(frame) {
        frames::Probe::Frame { info, .. } => {
            let rate_code = audio::ac3_rate_code(info.rate);
            Some(if info.enhanced {
                audio::dec3(&info, rate_code)
            } else {
                audio::dac3(&info, rate_code)
            })
        }
        _ => None,
    }
}
