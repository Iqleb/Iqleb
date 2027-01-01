use super::super::odp::pictures::natural_size_emu;
use super::*;

const DEFAULT_TILE_EMU: f64 = 914_400.0;
const FULL_TILE_SCALE: i64 = 100_000;

const FILL_ELEMENTS: [&str; 6] = [
    "noFill",
    "solidFill",
    "gradFill",
    "pattFill",
    "blipFill",
    "grpFill",
];

pub(super) fn blip_fill_node(properties: &Node) -> Option<&Node> {
    properties
        .elements()
        .find(|child| FILL_ELEMENTS.contains(&child.name.as_str()))
        .filter(|child| child.name == "blipFill")
}

impl ShapeReader<'_> {
    pub(super) fn blip_fill(&mut self, node: &Node) -> Result<ShapeFill, SafetyError> {
        let unsupported = || ShapeFill::Unsupported("picture".to_owned());
        let Some(blip) = node.child("blip") else {
            return Ok(unsupported());
        };
        let Some(part) = blip
            .relationship("embed")
            .and_then(|id| self.package.relationships.get(self.part, id))
            .map(|target| target.target.clone())
        else {
            return Ok(unsupported());
        };
        let head = self.package.head(&part)?;
        let media_type = if head.starts_with(b"\x89PNG\r\n\x1a\n") {
            "image/png"
        } else if head.starts_with(&[0xFF, 0xD8, 0xFF]) {
            "image/jpeg"
        } else {
            return Ok(unsupported());
        };
        let media = MediaId(part.clone());
        if !self.media.contains_key(&media) {
            let bytes = self.package.retain(&part, self.control)?;
            self.media.insert(
                media.clone(),
                EmbeddedMedia {
                    media_type: media_type.to_owned(),
                    bytes,
                },
            );
        }
        let retained = &self.media[&media];
        if !retained.bytes.is_empty() && !retained.is_bitmap_fill_picture() {
            return Ok(unsupported());
        }
        if node.child("srcRect").is_some() || blip.elements().next().is_some() {
            self.note(
                "picture fill",
                "a source crop or picture effect on the fill is not reproduced",
            );
        }
        let mode = if node.child("stretch").is_some() {
            BitmapMode::Stretch
        } else if let Some(tile) = node.child("tile") {
            let mode = BitmapMode::Tile(self.tile(tile, &media));
            if tile.attr("flip").is_some_and(|flip| flip != "none")
                || tile.attr("algn").is_some_and(|algn| algn != "tl")
            {
                self.note(
                    "picture fill",
                    "a tile flip or an alignment other than the top left is not reproduced",
                );
            }
            mode
        } else {
            return Ok(unsupported());
        };
        Ok(ShapeFill::Bitmap(BitmapFill { media, mode }))
    }

    fn tile(&self, node: &Node, media: &MediaId) -> BitmapTile {
        let (natural_width, natural_height) = self
            .media
            .get(media)
            .and_then(|media| natural_size_emu(&media.bytes))
            .unwrap_or((DEFAULT_TILE_EMU, DEFAULT_TILE_EMU));
        let extent = |scale: &str, natural: f64| {
            let thousandths = node.int(scale).unwrap_or(FULL_TILE_SCALE);
            (natural * thousandths as f64 / FULL_TILE_SCALE as f64)
                .round()
                .clamp(MIN_TILE_EXTENT_EMU as f64, MAX_TILE_EXTENT_EMU as f64) as i64
        };
        let offset = |name: &str| {
            node.int(name)
                .unwrap_or(0)
                .clamp(-MAX_TILE_EXTENT_EMU, MAX_TILE_EXTENT_EMU)
        };
        BitmapTile {
            width_emu: extent("sx", natural_width),
            height_emu: extent("sy", natural_height),
            offset_x_emu: offset("tx"),
            offset_y_emu: offset("ty"),
        }
    }
}
