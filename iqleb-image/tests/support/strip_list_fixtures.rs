pub fn strips(
    (width, samples, photometric): (u32, u16, u16),
    places: &[(usize, usize)],
    data: &[u8],
) -> Vec<u8> {
    let rows = places.len() as u32;
    chunked((width, rows), (samples, photometric), None, places, data)
}

pub fn tiles(
    size: (u32, u32),
    tile: (u32, u32),
    places: &[(usize, usize)],
    data: &[u8],
) -> Vec<u8> {
    chunked(size, (1, 1), Some(tile), places, data)
}

fn chunked(
    (width, height): (u32, u32),
    (samples, photometric): (u16, u16),
    tile: Option<(u32, u32)>,
    places: &[(usize, usize)],
    data: &[u8],
) -> Vec<u8> {
    let chunks = places.len() as u32;
    let mut tiff = b"II\x2a\0\0\0\0\0".to_vec();
    let start = tiff.len() as u32;
    tiff.extend(data);
    let mut list = |values: Vec<u32>| {
        let at = tiff.len() as u32;
        tiff.extend(values.iter().flat_map(|value| value.to_le_bytes()));
        match values[..] {
            [only] => only,
            _ => at,
        }
    };
    let offsets = list(places.iter().map(|(at, _)| start + *at as u32).collect());
    let counts = list(places.iter().map(|(_, count)| *count as u32).collect());
    let bits = tiff.len() as u32;
    tiff.extend((0..samples).flat_map(|_| 8u16.to_le_bytes()));
    let bits = if samples > 2 { bits } else { 8 };
    let ifd = tiff.len() as u32;
    let mut entries = vec![
        (256u16, 4u16, 1, width),
        (257, 4, 1, height),
        (258, 3, u32::from(samples), bits),
        (259, 3, 1, 7),
        (262, 3, 1, u32::from(photometric)),
        (277, 3, 1, u32::from(samples)),
    ];
    match tile {
        Some((across, down)) => entries.extend([
            (322, 4, 1, across),
            (323, 4, 1, down),
            (324, 4, chunks, offsets),
            (325, 4, chunks, counts),
        ]),
        None => entries.extend([
            (273, 4, chunks, offsets),
            (278, 4, 1, 1),
            (279, 4, chunks, counts),
        ]),
    }
    entries.sort_by_key(|entry| entry.0);
    tiff.extend((entries.len() as u16).to_le_bytes());
    for (tag, kind, count, value) in entries {
        tiff.extend(tag.to_le_bytes());
        tiff.extend(kind.to_le_bytes());
        tiff.extend(count.to_le_bytes());
        tiff.extend(value.to_le_bytes());
    }
    tiff.extend([0; 4]);
    tiff[4..8].copy_from_slice(&ifd.to_le_bytes());
    tiff
}

pub fn padded(jpeg: &[u8], bytes: usize) -> Vec<u8> {
    let mut out = jpeg[..2].to_vec();
    let mut left = bytes;
    while left > 0 {
        let part = left.min(60_000);
        out.extend([0xff, 0xec]);
        out.extend((part as u16 + 2).to_be_bytes());
        out.resize(out.len() + part, 0);
        left -= part;
    }
    out.extend(&jpeg[2..]);
    out
}
