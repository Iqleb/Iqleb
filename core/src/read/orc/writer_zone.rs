use bytes::Bytes;
use orc_rust::proto;
use orc_rust::reader::ChunkReader;
use orc_rust::stripe::StripeMetadata;
use prost::Message;
use std::path::Path;

use super::chunks::GuardedFile;
use super::compression::decompress_footer;
use super::errors::undecodable;
use super::tail::MAX_ORC_METADATA_BYTES;
use crate::IqlebError;

const MAX_ORIGINAL_BLOCK_BYTES: usize = (1 << 23) - 1;
const MAX_SHOWN_ZONE_CHARS: usize = 64;
pub(super) const INVALID_WRITER_ZONE: &str = "invalid writer timezone";
const JAVA_SHORT_ZONES: [(&str, &str); 25] = [
    ("ACT", "Australia/Darwin"),
    ("AET", "Australia/Sydney"),
    ("AGT", "America/Argentina/Buenos_Aires"),
    ("ART", "Africa/Cairo"),
    ("AST", "America/Anchorage"),
    ("BET", "America/Sao_Paulo"),
    ("BST", "Asia/Dhaka"),
    ("CAT", "Africa/Harare"),
    ("CNT", "America/St_Johns"),
    ("CST", "America/Chicago"),
    ("CTT", "Asia/Shanghai"),
    ("EAT", "Africa/Addis_Ababa"),
    ("ECT", "Europe/Paris"),
    ("IET", "America/Indiana/Indianapolis"),
    ("IST", "Asia/Kolkata"),
    ("JST", "Asia/Tokyo"),
    ("MIT", "Pacific/Apia"),
    ("NET", "Asia/Yerevan"),
    ("NST", "Pacific/Auckland"),
    ("PLT", "Asia/Karachi"),
    ("PNT", "America/Phoenix"),
    ("PRT", "America/Puerto_Rico"),
    ("PST", "America/Los_Angeles"),
    ("SST", "Pacific/Guadalcanal"),
    ("VST", "Asia/Ho_Chi_Minh"),
];

pub(super) fn patch_writer_zone(
    reader: &mut GuardedFile,
    path: &Path,
    info: &StripeMetadata,
    compression: u64,
    timestamps: bool,
) -> Result<(), IqlebError> {
    let offset = info.footer_offset().map_err(|_| undecodable(path))?;
    let length = info.footer_length();
    let raw = reader
        .get_bytes(offset, length)
        .map_err(|_| undecodable(path))?;
    let decoded = decompress_footer(path, &raw, compression, MAX_ORC_METADATA_BYTES)?;
    let mut footer =
        proto::StripeFooter::decode(decoded.as_slice()).map_err(|_| undecodable(path))?;
    let zone = footer.writer_timezone.take().unwrap_or_default();
    let replacement = match JAVA_SHORT_ZONES.iter().find(|(short, _)| *short == zone) {
        Some((_, iana)) => iana,
        None if zone.is_empty() || !timestamps => "UTC",
        None => {
            let mut shown: String = zone
                .chars()
                .take(MAX_SHOWN_ZONE_CHARS)
                .flat_map(char::escape_debug)
                .collect();
            if zone.chars().count() > MAX_SHOWN_ZONE_CHARS {
                shown.push('\u{2026}');
            }
            return Err(IqlebError::DocumentRefused {
                path: path.display().to_string(),
                code: "unsupported-feature",
                stage: "orc-stripe-footer",
                message: format!(
                    "the file's writer time zone \"{shown}\" is not one Iqleb knows, so it cannot place the file's timestamps; re-save the file from a program that writes an IANA zone name such as America/Los_Angeles"
                ),
            });
        }
    };
    footer.writer_timezone = Some(replacement.to_string());
    let encoded = footer.encode_to_vec();
    let bytes = if compression == 0 {
        encoded
    } else {
        encoded
            .chunks(MAX_ORIGINAL_BLOCK_BYTES)
            .flat_map(|chunk| {
                let header = ((chunk.len() as u32) << 1) | 1;
                header.to_le_bytes()[..3]
                    .iter()
                    .chain(chunk)
                    .copied()
                    .collect::<Vec<u8>>()
            })
            .collect()
    };
    reader.patched = Some((offset, length, Bytes::from(bytes)));
    Ok(())
}
