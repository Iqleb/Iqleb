use super::super::alac::AlacConfig;
use super::super::bytes::{damaged, unsupported, Bytes};
use super::super::error::CodecError;
use super::boxes::{children, full_box, FourCc};

const MPEG4_AUDIO: u8 = 0x40;
const MPEG2_AAC: [u8; 3] = [0x66, 0x67, 0x68];
const MPEG_LAYER_3: [u8; 2] = [0x69, 0x6B];

fn descriptor<'a>(fields: &mut Bytes<'a>, tag: u8) -> Result<Option<Bytes<'a>>, CodecError> {
    while fields.left() > 0 {
        let [found] = fields.array()?;
        let mut size = 0_usize;
        for _ in 0..4 {
            let [byte] = fields.array()?;
            size = size << 7 | usize::from(byte & 0x7F);
            if byte & 0x80 == 0 {
                break;
            }
        }
        let body = fields.take(size.min(fields.left()))?;
        if found == tag {
            return Ok(Some(Bytes::new(body)));
        }
    }
    Ok(None)
}

fn object_type(config: &[u8]) -> Option<u16> {
    let first = u16::from(*config.first()?) >> 3;
    if first != 31 {
        return Some(first);
    }
    let packed = u16::from_be_bytes([config[0], *config.get(1)?]);
    Some(32 + ((packed >> 5) & 0x3F))
}

fn aac_profile(object: Option<u16>) -> String {
    match object {
        Some(1) => "AAC Main".to_string(),
        Some(2) => "AAC-LC".to_string(),
        Some(3) => "AAC SSR".to_string(),
        Some(4) => "AAC LTP".to_string(),
        Some(5) => "HE-AAC".to_string(),
        Some(23) => "AAC-LD".to_string(),
        Some(29) => "HE-AAC v2".to_string(),
        Some(39) => "AAC-ELD".to_string(),
        Some(42) => "xHE-AAC".to_string(),
        Some(other) => format!("MPEG-4 audio object type {other}"),
        None => "AAC".to_string(),
    }
}

fn mpeg4_audio(esds: Option<&[u8]>) -> Result<String, CodecError> {
    let Some(esds) = esds else {
        return Ok("AAC".to_string());
    };
    let mut fields = Bytes::new(full_box(esds)?.1);
    let Some(mut stream) = descriptor(&mut fields, 0x03)? else {
        return Ok("AAC".to_string());
    };
    stream.u16_be()?;
    let [flags] = stream.array()?;
    if flags & 0x80 != 0 {
        stream.u16_be()?;
    }
    if flags & 0x40 != 0 {
        let [length] = stream.array()?;
        stream.take(usize::from(length))?;
    }
    if flags & 0x20 != 0 {
        stream.u16_be()?;
    }
    let Some(mut decoder) = descriptor(&mut stream, 0x04)? else {
        return Ok("AAC".to_string());
    };
    let [indication] = decoder.array()?;
    if MPEG_LAYER_3.contains(&indication) {
        return Ok("MP3".to_string());
    }
    if MPEG2_AAC.contains(&indication) {
        return Ok("MPEG-2 AAC".to_string());
    }
    if indication != MPEG4_AUDIO {
        return Ok(format!("MPEG-4 object type {indication:#04x}"));
    }
    decoder.take(12)?;
    let specific = descriptor(&mut decoder, 0x05)?;
    Ok(aac_profile(specific.and_then(|mut info| {
        let left = info.left();
        info.take(left).ok().and_then(object_type)
    })))
}

fn entry_children<'a>(
    kind: &FourCc,
    body: &'a [u8],
) -> Result<Vec<(FourCc, &'a [u8])>, CodecError> {
    let mut fields = Bytes::new(body);
    fields.take(8)?;
    let version = fields.u16_be()?;
    fields.take(18)?;
    match version {
        0 => {}
        1 => {
            fields.take(16)?;
        }
        2 => {
            fields.take(36)?;
        }
        other => {
            return Err(damaged(format!(
                "the '{}' sample description has version {other}",
                String::from_utf8_lossy(kind)
            )))
        }
    }
    let rest = fields.take(fields.left())?;
    let mut found = children(rest)?;
    if let Some(wave) = found
        .iter()
        .find(|(kind, _)| kind == b"wave")
        .map(|(_, body)| *body)
    {
        found.extend(children(wave)?);
    }
    Ok(found)
}

pub(super) fn sample_entry(stsd: &[u8]) -> Result<AlacConfig, CodecError> {
    let mut fields = Bytes::new(full_box(stsd)?.1);
    let count = fields.u32_be()?;
    if count != 1 {
        return Err(unsupported(format!(
            "a sound track with {count} sample descriptions; only one converts"
        )));
    }
    let entries = children(fields.take(fields.left())?)?;
    let (kind, body) = entries
        .first()
        .ok_or_else(|| damaged("the sound track has no sample description"))?;
    let nested = entry_children(kind, body)?;
    let find = |wanted: &FourCc| {
        nested
            .iter()
            .find(|(found, _)| found == wanted)
            .map(|(_, body)| *body)
    };
    match kind {
        b"alac" => {
            let cookie =
                find(b"alac").ok_or_else(|| damaged("the ALAC track has no configuration"))?;
            AlacConfig::parse(full_box(cookie)?.1)
        }
        b"mp4a" => {
            let name = mpeg4_audio(find(b"esds"))?;
            Err(unsupported(if name == "MP3" {
                "MP3 audio in an MP4 container; only ALAC M4A files convert".to_string()
            } else {
                format!("{name} audio; AAC is under an active patent pool, so Iqleb has no AAC decoder and only ALAC M4A files convert")
            }))
        }
        b"enca" => Err(unsupported(
            "encrypted (DRM-protected) audio; only unprotected ALAC M4A files convert",
        )),
        other => Err(unsupported(format!(
            "'{}' audio in an MP4 container; only ALAC M4A files convert",
            String::from_utf8_lossy(other)
        ))),
    }
}
