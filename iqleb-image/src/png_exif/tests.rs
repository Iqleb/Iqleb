use super::*;
use crate::fixtures::{
    exif_chunk, indexed_png, interlaced_gray_png, png_chunk, split_idat, stored_zlib, with_chunk,
};
use crate::frames::fixture;
use crate::{decode_from_memory, read_header_from_memory, EncodeFormat, ImageOptions};
use std::io::Cursor;
mod support;
use support::{
    dynamic_bomb_zlib, exif_payload, good_text, hex, profile_text, raw_profile_data, repeated_zlib,
    stored_blocks_zlib, text_chunk, unhex, zlib_text_chunk, DYNAMIC_ZLIB_HEX, FORMS, KEYWORDS,
};

mod animation;
mod fixture_helpers;
mod raw_profile;
mod raw_profile_bombs;
mod raw_profile_damage;
mod trailing_exif;
