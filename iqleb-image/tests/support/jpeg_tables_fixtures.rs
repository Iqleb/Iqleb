use iqleb_image::{decode_from_memory, decode_from_path, DecodedImage, ImageError};

pub fn with_tables(tiff: Vec<u8>, tables: &[u8]) -> Vec<u8> {
    with_tag(tiff, 0x015b, tables)
}

pub fn with_tag(mut tiff: Vec<u8>, tag: u16, value: &[u8]) -> Vec<u8> {
    let long = |value: usize| u32::try_from(value).unwrap().to_le_bytes();
    let at = u32::from_le_bytes(tiff[4..8].try_into().unwrap()) as usize;
    let count = usize::from(u16::from_le_bytes([tiff[at], tiff[at + 1]]));
    let mut entries: Vec<Vec<u8>> = tiff[at + 2..at + 2 + count * 12]
        .chunks(12)
        .map(<[u8]>::to_vec)
        .collect();
    tiff.resize(tiff.len() + tiff.len() % 2, 0);
    let mut entry = tag.to_le_bytes().to_vec();
    entry.extend([7, 0]);
    entry.extend(long(value.len()));
    if value.len() <= 4 {
        let mut inline = value.to_vec();
        inline.resize(4, 0);
        entry.extend(inline);
    } else {
        entry.extend(long(tiff.len()));
        tiff.extend(value);
    }
    entries.push(entry);
    entries.sort_by_key(|entry| u16::from_le_bytes([entry[0], entry[1]]));
    tiff.resize(tiff.len() + tiff.len() % 2, 0);
    let ifd = tiff.len();
    tiff.extend(u16::try_from(entries.len()).unwrap().to_le_bytes());
    tiff.extend(entries.concat());
    tiff.extend([0; 4]);
    tiff[4..8].copy_from_slice(&long(ifd));
    tiff
}

pub fn from_path(bytes: &[u8]) -> Result<DecodedImage, ImageError> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("scan.tif");
    std::fs::write(&path, bytes).unwrap();
    decode_from_path(&path)
}

pub fn both(bytes: &[u8]) -> Vec<Result<DecodedImage, ImageError>> {
    vec![from_path(bytes), decode_from_memory(bytes)]
}
