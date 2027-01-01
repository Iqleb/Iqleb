use crate::read::geodata::model::{Dropped, Geometry, Vertices};
use crate::read::geodata::wkb;

const MAGIC: [u8; 2] = *b"GP";
const FIXED_BYTES: usize = 8;
const EMPTY_FLAG: u8 = 0x10;
const EXTENDED_FLAG: u8 = 0x20;
const RESERVED_FLAGS: u8 = 0xC0;

pub(super) struct Decoded {
    pub(super) geometry: Option<Geometry>,
    pub(super) dropped: Dropped,
}

fn envelope_bytes(indicator: u8) -> Result<usize, String> {
    match indicator {
        0 => Ok(0),
        1 => Ok(32),
        2 | 3 => Ok(48),
        4 => Ok(64),
        other => Err(format!("its envelope indicator is {other}, not 0 to 4")),
    }
}

pub(super) fn decode(blob: &[u8], vertices: &mut Vertices) -> Result<Decoded, String> {
    if blob.len() < FIXED_BYTES || blob[..2] != MAGIC {
        return Err("it does not start with the GeoPackage binary header 'GP'".to_owned());
    }
    if blob[2] != 0 {
        return Err(format!(
            "its GeoPackage binary version is {}, not 0",
            blob[2]
        ));
    }
    let flags = blob[3];
    if flags & EXTENDED_FLAG != 0 {
        return Err("it uses ExtendedGeoPackageBinary, which Iqleb does not read".to_owned());
    }
    if flags & RESERVED_FLAGS != 0 {
        return Err("it sets reserved header flag bits".to_owned());
    }
    let start = FIXED_BYTES + envelope_bytes((flags >> 1) & 0x07)?;
    let Some(body) = blob.get(start..) else {
        return Err("it ends inside the envelope".to_owned());
    };
    if body.is_empty() && flags & EMPTY_FLAG != 0 {
        return Ok(Decoded {
            geometry: None,
            dropped: Dropped::default(),
        });
    }
    let mut geometry = wkb::decode(body, vertices)?;
    let dropped = geometry.normalize();
    Ok(Decoded {
        geometry: Some(geometry),
        dropped,
    })
}
