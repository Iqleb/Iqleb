use std::rc::Rc;

use super::super::{
    BitmapFill, BitmapMode, BitmapTile, EmbeddedMedia, ShapeFill, MAX_TILE_EXTENT_EMU,
    MIN_TILE_EXTENT_EMU,
};
use super::pictures::{natural_size_emu, Picture};
use super::reader::Reader;
use super::styles::{length_emu, percent, StyleProps};
use crate::document_security::SafetyError;

const DEFAULT_TILE_EMU: f64 = 914_400.0;

impl Reader<'_> {
    pub(super) fn bitmap_fill(&mut self, props: &StyleProps) -> Result<ShapeFill, SafetyError> {
        let unsupported = || ShapeFill::Unsupported("bitmap".to_owned());
        let Some(href) = props
            .fill_image
            .as_deref()
            .and_then(|name| self.styles.fill_images.get(name))
            .cloned()
        else {
            return Ok(unsupported());
        };
        if props.repeat.as_deref() == Some("no-repeat") {
            return Ok(unsupported());
        }
        let Picture::Media(media) = self.picture_from_href(&href)? else {
            return Ok(unsupported());
        };
        let Some(embedded) = self.media.get(&media) else {
            return Ok(unsupported());
        };
        if !embedded.is_bitmap_fill_picture() {
            return Ok(unsupported());
        }
        let mode = if props.repeat.as_deref() == Some("stretch") {
            BitmapMode::Stretch
        } else {
            BitmapMode::Tile(self.tile(embedded, props))
        };
        if matches!(mode, BitmapMode::Tile(_)) {
            let [width, height, _, _, reference, row_offset] = &props.tile;
            let unreproduced = [width, height].iter().any(|size| {
                size.as_deref()
                    .is_some_and(|value| length_emu(value).is_none())
            }) || reference
                .as_deref()
                .is_some_and(|value| value != "top-left")
                || row_offset.is_some();
            if unreproduced {
                self.note(
                    "bitmap fill",
                    "a tile size in percent, a reference point other than the top left or a repeat offset is not reproduced",
                );
            }
        }
        Ok(ShapeFill::Bitmap(BitmapFill { media, mode }))
    }

    fn tile(&self, media: &EmbeddedMedia, props: &StyleProps) -> BitmapTile {
        let [width, height, offset_x, offset_y, ..] = &props.tile;
        let (natural_width, natural_height) =
            natural_size_emu(&media.bytes).unwrap_or((DEFAULT_TILE_EMU, DEFAULT_TILE_EMU));
        let extent = |authored: &Option<Rc<str>>, natural: f64| {
            authored
                .as_deref()
                .and_then(length_emu)
                .unwrap_or(natural.round() as i64)
                .clamp(MIN_TILE_EXTENT_EMU, MAX_TILE_EXTENT_EMU)
        };
        let width_emu = extent(width, natural_width);
        let height_emu = extent(height, natural_height);
        let offset = |authored: &Option<Rc<str>>, extent: i64| {
            authored.as_deref().and_then(percent).map_or(0, |share| {
                (extent as f64 * share / 100.0)
                    .round()
                    .clamp(-(MAX_TILE_EXTENT_EMU as f64), MAX_TILE_EXTENT_EMU as f64)
                    as i64
            })
        };
        BitmapTile {
            width_emu,
            height_emu,
            offset_x_emu: offset(offset_x, width_emu),
            offset_y_emu: offset(offset_y, height_emu),
        }
    }
}
