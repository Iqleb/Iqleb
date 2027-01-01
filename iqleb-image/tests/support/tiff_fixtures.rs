#[derive(Clone)]
pub(super) struct Page {
    width: u32,
    height: u32,
    pixels: Vec<u8>,
    tags: Vec<(u16, Vec<u16>)>,
    rationals: Vec<(u16, Vec<u32>)>,
}

impl Page {
    pub(super) fn new(width: u32, height: u32, pixels: Vec<u8>, tags: &[(u16, &[u16])]) -> Self {
        Self {
            width,
            height,
            pixels,
            tags: tags
                .iter()
                .map(|(tag, values)| (*tag, values.to_vec()))
                .collect(),
            rationals: Vec::new(),
        }
    }

    #[allow(dead_code)]
    pub(super) fn rational(mut self, tag: u16, values: &[u32]) -> Self {
        self.rationals.push((tag, values.to_vec()));
        self
    }

    fn rgb(width: u32, height: u32, pixels: Vec<u8>) -> Self {
        assert_eq!(pixels.len(), (width * height * 3) as usize);
        Self::new(
            width,
            height,
            pixels,
            &[(258, &[8, 8, 8]), (262, &[2]), (277, &[3])],
        )
    }

    fn oriented(mut self, orientation: u16) -> Self {
        self.tags.push((274, vec![orientation]));
        self
    }
}

pub fn multipage_tiff() -> Vec<u8> {
    let pages = vec![
        Page::rgb(2, 1, vec![220, 20, 20, 220, 20, 20]),
        Page::rgb(
            2,
            3,
            vec![
                255, 0, 0, 0, 255, 0, 0, 0, 255, 255, 255, 0, 255, 0, 255, 0, 255, 255,
            ],
        )
        .oriented(6),
        Page::rgb(1, 2, vec![20, 20, 220, 20, 20, 220]),
    ];
    build(&pages).0
}

pub fn expected_page(index: usize) -> (u32, u32, Vec<u8>) {
    let (width, height, pixels): (u32, u32, &[[u8; 4]]) = match index {
        0 => (2, 1, &[[220, 20, 20, 255], [220, 20, 20, 255]]),
        1 => (
            3,
            2,
            &[
                [255, 0, 255, 255],
                [0, 0, 255, 255],
                [255, 0, 0, 255],
                [0, 255, 255, 255],
                [255, 255, 0, 255],
                [0, 255, 0, 255],
            ],
        ),
        2 => (1, 2, &[[20, 20, 220, 255], [20, 20, 220, 255]]),
        _ => panic!("fixture has only three pages"),
    };
    (width, height, pixels.iter().flatten().copied().collect())
}

pub const VARIANT_PAGES: usize = 10;

pub fn variant_pages() -> Vec<u8> {
    build(&(0..VARIANT_PAGES).map(variant).collect::<Vec<_>>()).0
}

pub fn variant_page(index: usize) -> Vec<u8> {
    build(&[variant(index)]).0
}

pub fn expected_variant(index: usize) -> Result<(u32, u32, Vec<u8>), &'static str> {
    let opaque = |[r, g, b]: [u8; 3]| [r, g, b, 255];
    let grey = |level: u8, alpha: u8| [level, level, level, alpha];
    let (width, pixels) = match index {
        0 => (2, vec![opaque([220, 20, 20]), opaque([20, 220, 20])]),
        1 => (2, vec![grey(10, 255), grey(200, 255)]),
        2 => (
            3,
            [0, 1, 2, 3, 254, 255]
                .map(|i| opaque(palette_colour(8, i)))
                .to_vec(),
        ),
        3 => (
            2,
            [0, 1, 8, 15, 3, 7]
                .map(|i| opaque(palette_colour(4, i)))
                .to_vec(),
        ),
        4 => (2, vec![grey(51, 255), grey(255, 255)]),
        5 => (2, vec![grey(100, 200), grey(50, 255)]),
        6 => return Err("unknown photometric interpretation"),
        7 => return Err("colour type Gray(12) is unsupported"),
        8 => return Err("compression method Fax3 is unsupported"),
        9 => return Err("compression method Huffman is unsupported"),
        _ => panic!("fixture has only {VARIANT_PAGES} variant pages"),
    };
    let height = pixels.len() as u32 / width;
    Ok((width, height, pixels.into_iter().flatten().collect()))
}

fn variant(index: usize) -> Page {
    let float: Vec<u8> = [0.2f32, 1.0].iter().flat_map(|v| v.to_le_bytes()).collect();
    match index {
        0 => Page::rgb(2, 1, vec![220, 20, 20, 20, 220, 20]),
        1 => Page::new(2, 1, vec![10, 200], &[(258, &[8]), (262, &[1])]),
        2 => Page::new(
            3,
            2,
            vec![0, 1, 2, 3, 254, 255],
            &[(258, &[8]), (262, &[3]), (320, &colour_map(8))],
        ),
        3 => Page::new(
            3,
            2,
            vec![0x1f, 0x70, 0x08, 0x30],
            &[(258, &[4]), (262, &[3]), (320, &colour_map(4))],
        )
        .oriented(6),
        4 => Page::new(2, 1, float, &[(258, &[32]), (262, &[1]), (339, &[3])]),
        5 => Page::new(
            2,
            1,
            vec![100, 200, 50, 255],
            &[(258, &[8, 8]), (262, &[1]), (277, &[2]), (338, &[2])],
        ),
        6 => Page::new(2, 1, vec![7, 9], &[(258, &[8]), (262, &[32844])]),
        7 => Page::new(2, 1, vec![0x12, 0x3a, 0xbc], &[(258, &[12]), (262, &[1])]),
        8 => Page::new(2, 1, vec![0], &[(258, &[1]), (259, &[3]), (262, &[0])]),
        9 => Page::new(2, 1, vec![0], &[(258, &[1]), (259, &[2]), (262, &[0])]),
        _ => panic!("fixture has only {VARIANT_PAGES} variant pages"),
    }
}

fn palette_colour(bits: u32, index: usize) -> [u8; 3] {
    let level = (index * (255 / ((1 << bits) - 1))) as u8;
    [level, 255 - level, level.wrapping_mul(37)]
}

fn colour_map(bits: u32) -> Vec<u16> {
    let colours: Vec<[u8; 3]> = (0..1 << bits)
        .map(|index| palette_colour(bits, index))
        .collect();
    let red = colours.iter().map(|colour| u16::from(colour[0]) * 257);
    let green = colours.iter().map(|colour| u16::from(colour[1]) << 8);
    let blue = colours.iter().map(|colour| u16::from(colour[2]) * 257);
    red.chain(green).chain(blue).collect()
}

pub fn truncated_later_ifd_tiff() -> Vec<u8> {
    let (mut bytes, offsets) = build(&fixture_pages());
    bytes.truncate(offsets[1] as usize + 4);
    bytes
}

pub fn cyclic_ifd_tiff() -> Vec<u8> {
    let (mut bytes, offsets) = build(&fixture_pages());
    set_next_ifd(&mut bytes, offsets[1], offsets[1]);
    bytes
}

pub fn out_of_file_ifd_tiff() -> Vec<u8> {
    let (mut bytes, offsets) = build(&fixture_pages());
    let impossible = u32::try_from(bytes.len()).unwrap() + 4096;
    set_next_ifd(&mut bytes, offsets[0], impossible);
    bytes
}

pub fn oversized_later_page_tiff() -> Vec<u8> {
    let mut oversized = Page::rgb(1, 1, vec![0, 0, 0]);
    oversized.width = 20_000;
    oversized.height = 20_000;
    oversized.pixels = vec![0];
    build(&[Page::rgb(1, 1, vec![10, 20, 30]), oversized]).0
}

fn fixture_pages() -> Vec<Page> {
    vec![
        Page::rgb(1, 1, vec![220, 20, 20]),
        Page::rgb(1, 1, vec![20, 220, 20]),
    ]
}

pub(super) fn build(pages: &[Page]) -> (Vec<u8>, Vec<u32>) {
    assert!(!pages.is_empty());
    let mut out = b"II\x2a\0\x08\0\0\0".to_vec();
    let mut offsets = Vec::with_capacity(pages.len());
    for (index, page) in pages.iter().enumerate() {
        let start = out.len();
        offsets.push(u32::try_from(start).expect("fixture offsets fit classic TIFF"));
        let strip_bytes = u32::try_from(page.pixels.len()).unwrap();
        let mut entries: Vec<(u16, u16, Vec<u8>)> = page
            .tags
            .iter()
            .map(|(tag, values)| {
                let bytes = values.iter().flat_map(|value| value.to_le_bytes());
                (*tag, 3, bytes.collect())
            })
            .collect();
        entries.extend(page.rationals.iter().map(|(tag, values)| {
            let bytes = values.iter().flat_map(|value| value.to_le_bytes());
            (*tag, 5, bytes.collect())
        }));
        for (tag, value) in [
            (256, page.width),
            (257, page.height),
            (273, 0),
            (278, page.height),
            (279, strip_bytes),
        ] {
            entries.push((tag, 4, value.to_le_bytes().to_vec()));
        }
        entries.sort_by_key(|(tag, _, _)| *tag);

        let mut spill = start + 2 + entries.len() * 12 + 4;
        let spilled_len: usize = entries
            .iter()
            .map(|(_, _, bytes)| if bytes.len() > 4 { bytes.len() } else { 0 })
            .sum();
        let pixels_at = spill + spilled_len;
        let end = pixels_at + page.pixels.len();

        out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        let mut spilled = Vec::with_capacity(spilled_len);
        for (tag, kind, mut bytes) in entries {
            if tag == 273 {
                bytes = (pixels_at as u32).to_le_bytes().to_vec();
            }
            let count = bytes.len()
                / match kind {
                    3 => 2,
                    5 => 8,
                    _ => 4,
                };
            out.extend_from_slice(&tag.to_le_bytes());
            out.extend_from_slice(&kind.to_le_bytes());
            out.extend_from_slice(&(count as u32).to_le_bytes());
            if bytes.len() > 4 {
                out.extend_from_slice(&(spill as u32).to_le_bytes());
                spill += bytes.len();
                spilled.extend(bytes);
            } else {
                bytes.resize(4, 0);
                out.extend(bytes);
            }
        }
        let next = if index + 1 < pages.len() { end } else { 0 };
        out.extend_from_slice(&(next as u32).to_le_bytes());
        out.extend(spilled);
        out.extend_from_slice(&page.pixels);
    }

    (out, offsets)
}

#[allow(dead_code)]
pub(super) fn with_directory(mut out: Vec<u8>, mut entries: Vec<(u16, u16, u32, u32)>) -> Vec<u8> {
    let ifd = out.len() as u32;
    entries.sort_by_key(|entry| entry.0);
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    for (tag, kind, count, value) in entries {
        out.extend_from_slice(&tag.to_le_bytes());
        out.extend_from_slice(&kind.to_le_bytes());
        out.extend_from_slice(&count.to_le_bytes());
        out.extend_from_slice(&value.to_le_bytes());
    }
    out.extend_from_slice(&0u32.to_le_bytes());
    out[4..8].copy_from_slice(&ifd.to_le_bytes());
    out
}

fn set_next_ifd(bytes: &mut [u8], ifd_offset: u32, next: u32) {
    let start = ifd_offset as usize;
    let count = u16::from_le_bytes([bytes[start], bytes[start + 1]]) as usize;
    let next_pos = start + 2 + count * 12;
    bytes[next_pos..next_pos + 4].copy_from_slice(&next.to_le_bytes());
}
