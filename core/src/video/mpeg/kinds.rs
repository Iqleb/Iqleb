use super::psi::PmtStream;
use super::track::EsKind;
use crate::video::stream::StreamKind;

pub(super) enum Class {
    Es(EsKind),
    Skip(StreamKind, String),
}

fn skip(kind: StreamKind, name: &str) -> Class {
    Class::Skip(kind, name.to_string())
}

pub(super) fn classify(stream: &PmtStream) -> Class {
    let has = |tag: u8| stream.descriptors.iter().any(|(code, _)| *code == tag);
    match stream.stream_type {
        0x01 | 0x02 => Class::Es(EsKind::Mpeg2Video),
        0x03 | 0x04 => Class::Es(EsKind::MpegAudio),
        0x0F => Class::Es(EsKind::AacAdts),
        0x11 => Class::Es(EsKind::AacLatm),
        0x1B => Class::Es(EsKind::Avc),
        0x24 => Class::Es(EsKind::Hevc),
        0x81 | 0x84 | 0x87 | 0xA1 => Class::Es(EsKind::Ac3),
        0x10 => skip(StreamKind::Video, "MPEG-4 Visual"),
        0xEA => skip(StreamKind::Video, "VC-1"),
        0x80 => skip(StreamKind::Audio, "LPCM"),
        0x82 | 0x85 | 0x86 | 0x8A | 0xA2 => skip(StreamKind::Audio, "DTS"),
        0x83 => skip(StreamKind::Audio, "Dolby TrueHD"),
        0x90 => skip(StreamKind::Subtitle, "PGS subtitles"),
        0x92 => skip(StreamKind::Subtitle, "text subtitles"),
        0x91 => skip(StreamKind::Data, "interactive graphics"),
        0x06 if has(0x6A) || has(0x7A) => Class::Es(EsKind::Ac3),
        0x06 if has(0x7B) => skip(StreamKind::Audio, "DTS"),
        0x06 if has(0x59) => skip(StreamKind::Subtitle, "DVB subtitles"),
        0x06 if has(0x56) => skip(StreamKind::Subtitle, "teletext"),
        0x06 => skip(StreamKind::Data, "private data"),
        other => Class::Skip(StreamKind::Data, format!("stream type 0x{other:02X}")),
    }
}

pub(super) fn language(stream: &PmtStream) -> Option<String> {
    let (_, body) = stream.descriptors.iter().find(|(code, _)| *code == 0x0A)?;
    let code = std::str::from_utf8(body.get(..3)?)
        .ok()?
        .to_ascii_lowercase();
    (code.chars().all(|c| c.is_ascii_lowercase()) && code != "und").then_some(code)
}

pub(super) fn skipped_view(stream: &PmtStream) -> (StreamKind, String) {
    match classify(stream) {
        Class::Skip(kind, name) => (kind, name),
        Class::Es(kind) => {
            let (kind, name) = match kind {
                EsKind::Avc => (StreamKind::Video, "H.264"),
                EsKind::Hevc => (StreamKind::Video, "HEVC"),
                EsKind::Mpeg2Video => (StreamKind::Video, "MPEG-2 video"),
                EsKind::AacAdts | EsKind::AacLatm => (StreamKind::Audio, "AAC"),
                EsKind::Ac3 => (StreamKind::Audio, "AC-3"),
                EsKind::MpegAudio => (StreamKind::Audio, "MPEG audio"),
            };
            (kind, name.to_string())
        }
    }
}
