use image::codecs::jpeg::JpegEncoder;
use image::ExtendedColorType;

pub const CFA: u16 = 32803;

pub struct Entry {
    pub tag: u16,
    pub kind: u16,
    pub count: u32,
    pub value: [u8; 4],
}

pub struct Tiff {
    pub bytes: Vec<u8>,
    pub big: bool,
}

impl Tiff {
    pub fn new(big: bool) -> Self {
        let mut bytes = if big {
            b"MM\0*".to_vec()
        } else {
            b"II*\0".to_vec()
        };
        bytes.extend([0; 4]);
        Tiff { bytes, big }
    }

    pub fn short_bytes(&self, value: u16) -> [u8; 2] {
        if self.big {
            value.to_be_bytes()
        } else {
            value.to_le_bytes()
        }
    }

    pub fn long_bytes(&self, value: u32) -> [u8; 4] {
        if self.big {
            value.to_be_bytes()
        } else {
            value.to_le_bytes()
        }
    }

    pub fn append(&mut self, data: &[u8]) -> u32 {
        if self.bytes.len() % 2 == 1 {
            self.bytes.push(0);
        }
        let at = self.bytes.len() as u32;
        self.bytes.extend(data);
        at
    }

    pub fn reserve(&mut self, entries: usize) -> u32 {
        self.append(&vec![0; 2 + entries * 12 + 4])
    }

    pub fn fill(&mut self, at: u32, entries: &[Entry], next: u32) {
        let mut block = self.short_bytes(entries.len() as u16).to_vec();
        for entry in entries {
            block.extend(self.short_bytes(entry.tag));
            block.extend(self.short_bytes(entry.kind));
            block.extend(self.long_bytes(entry.count));
            block.extend(entry.value);
        }
        block.extend(self.long_bytes(next));
        self.bytes[at as usize..at as usize + block.len()].copy_from_slice(&block);
    }

    pub fn directory(&mut self, entries: &[Entry], next: u32) -> u32 {
        let at = self.reserve(entries.len());
        self.fill(at, entries, next);
        at
    }

    pub fn first(&mut self, at: u32) {
        let bytes = self.long_bytes(at);
        self.bytes[4..8].copy_from_slice(&bytes);
    }

    pub fn short(&self, tag: u16, value: u16) -> Entry {
        let mut field = [0; 4];
        field[..2].copy_from_slice(&self.short_bytes(value));
        Entry {
            tag,
            kind: 3,
            count: 1,
            value: field,
        }
    }

    pub fn long(&self, tag: u16, value: u32) -> Entry {
        Entry {
            tag,
            kind: 4,
            count: 1,
            value: self.long_bytes(value),
        }
    }

    fn field(&mut self, tag: u16, kind: u16, count: usize, data: &[u8]) -> Entry {
        let mut value = [0; 4];
        if data.len() <= 4 {
            value[..data.len()].copy_from_slice(data);
        } else {
            let at = self.append(data);
            value = self.long_bytes(at);
        }
        Entry {
            tag,
            kind,
            count: count as u32,
            value,
        }
    }

    pub fn longs(&mut self, tag: u16, values: &[u32]) -> Entry {
        let data: Vec<u8> = values.iter().flat_map(|v| self.long_bytes(*v)).collect();
        self.field(tag, 4, values.len(), &data)
    }

    pub fn ascii(&mut self, tag: u16, text: &str) -> Entry {
        let data = [text.as_bytes(), &[0]].concat();
        self.field(tag, 2, data.len(), &data)
    }
}

pub fn pixels(width: u32, height: u32, seed: u8) -> Vec<u8> {
    let mut out = Vec::new();
    for y in 0..height {
        for x in 0..width {
            out.extend([
                (x * 255 / width.max(1)) as u8,
                (y * 255 / height.max(1)) as u8,
                seed,
            ]);
        }
    }
    out
}

pub fn jpeg(width: u32, height: u32, seed: u8) -> Vec<u8> {
    let mut out = Vec::new();
    JpegEncoder::new_with_quality(&mut out, 90)
        .encode(
            &pixels(width, height, seed),
            width,
            height,
            ExtendedColorType::Rgb8,
        )
        .unwrap();
    out
}

pub fn segment(marker: u8, payload: &[u8]) -> Vec<u8> {
    let mut out = vec![0xFF, marker];
    out.extend(((payload.len() + 2) as u16).to_be_bytes());
    out.extend(payload);
    out
}

pub fn with_segment(jpeg: &[u8], segment: &[u8]) -> Vec<u8> {
    let mut out = jpeg[..2].to_vec();
    out.extend(segment);
    out.extend(&jpeg[2..]);
    out
}

pub fn exif(orientation: Option<u16>, colour_space: Option<u16>, interop: Option<&str>) -> Vec<u8> {
    let mut tiff = Tiff::new(false);
    let mut interop_at = 0;
    if let Some(index) = interop {
        let entry = tiff.ascii(1, index);
        interop_at = tiff.directory(&[entry], 0);
    }
    let mut exif_entries = Vec::new();
    if let Some(space) = colour_space {
        exif_entries.push(tiff.short(0xA001, space));
    }
    if interop.is_some() {
        exif_entries.push(tiff.long(0xA005, interop_at));
    }
    let exif_at = tiff.directory(&exif_entries, 0);
    let mut entries = Vec::new();
    if let Some(orientation) = orientation {
        entries.push(tiff.short(274, orientation));
    }
    entries.push(tiff.long(34665, exif_at));
    let first = tiff.directory(&entries, 0);
    tiff.first(first);
    let mut payload = b"Exif\0\0".to_vec();
    payload.extend(&tiff.bytes);
    segment(0xE1, &payload)
}

#[derive(Clone)]
pub struct Raw {
    pub big: bool,
    pub make: &'static str,
    pub model: &'static str,
    pub orientation: Option<u16>,
    pub exif_size: Option<(u32, u32)>,
    pub crop: Option<(u32, u32)>,
    pub active_area: Option<[u32; 4]>,
    pub sensor: Option<(u32, u32)>,
    pub previews: Vec<Vec<u8>>,
    pub tico: bool,
}

impl Raw {
    pub fn new(previews: Vec<Vec<u8>>) -> Self {
        Raw {
            big: false,
            make: "Acme",
            model: "Acme X1",
            orientation: None,
            exif_size: None,
            crop: None,
            active_area: None,
            sensor: None,
            previews,
            tico: false,
        }
    }

    pub fn bytes(&self) -> Vec<u8> {
        let mut tiff = Tiff::new(self.big);
        let mut subs = Vec::new();
        if let Some((width, height)) = self.sensor {
            let strip = tiff.append(&if self.tico {
                let mut data = b"\xff\x10\xff\x50\x00\x22CONTACT_INTOPIX_".to_vec();
                data.extend([0; 16]);
                data
            } else {
                vec![0; 32]
            });
            let entries = [
                tiff.long(256, width),
                tiff.long(257, height),
                tiff.short(259, 34713),
                tiff.short(262, CFA),
                tiff.long(273, strip),
                tiff.long(279, 32),
            ];
            subs.push(tiff.directory(&entries, 0));
        }
        for preview in &self.previews {
            let (width, height) = jpeg_size(preview);
            let at = tiff.append(preview);
            let entries = [
                tiff.long(256, width),
                tiff.long(257, height),
                tiff.short(259, 7),
                tiff.short(262, 6),
                tiff.long(273, at),
                tiff.long(279, preview.len() as u32),
            ];
            subs.push(tiff.directory(&entries, 0));
        }
        let mut entries = vec![tiff.ascii(271, self.make), tiff.ascii(272, self.model)];
        if let Some(orientation) = self.orientation {
            entries.push(tiff.short(274, orientation));
        }
        if !subs.is_empty() {
            entries.push(tiff.longs(330, &subs));
        }
        if let Some((width, height)) = self.exif_size {
            let exif_entries = [tiff.long(0xA002, width), tiff.long(0xA003, height)];
            let exif_at = tiff.directory(&exif_entries, 0);
            entries.push(tiff.long(34665, exif_at));
        }
        if let Some((width, height)) = self.crop {
            entries.push(tiff.longs(50720, &[width, height]));
        }
        if let Some(area) = self.active_area {
            entries.push(tiff.longs(50829, &area));
        }
        let first = tiff.directory(&entries, 0);
        tiff.first(first);
        tiff.bytes
    }
}

pub fn jpeg_size(jpeg: &[u8]) -> (u32, u32) {
    let at = jpeg
        .windows(2)
        .position(|pair| pair == [0xFF, 0xC0] || pair == [0xFF, 0xC2])
        .unwrap();
    let height = u16::from_be_bytes([jpeg[at + 5], jpeg[at + 6]]);
    let width = u16::from_be_bytes([jpeg[at + 7], jpeg[at + 8]]);
    (u32::from(width), u32::from(height))
}

pub fn write(dir: &tempfile::TempDir, name: &str, bytes: &[u8]) -> std::path::PathBuf {
    let path = dir.path().join(name);
    std::fs::write(&path, bytes).unwrap();
    path
}

pub const CANON_UUID: [u8; 16] = [
    0x85, 0xc0, 0xb6, 0x87, 0x82, 0x0f, 0x11, 0xe0, 0x81, 0x11, 0xf4, 0xce, 0x46, 0x2b, 0x6a, 0x48,
];

pub fn bx(kind: &[u8; 4], payload: &[u8]) -> Vec<u8> {
    let mut out = ((payload.len() + 8) as u32).to_be_bytes().to_vec();
    out.extend(kind);
    out.extend(payload);
    out
}

pub fn track(width: u16, height: u16, length: u32, offset: u64) -> Vec<u8> {
    let mut entry = 0u32.to_be_bytes().to_vec();
    entry.extend(1u32.to_be_bytes());
    entry.extend(120u32.to_be_bytes());
    entry.extend(b"CRAW");
    entry.extend([0; 6]);
    entry.extend(1u16.to_be_bytes());
    entry.extend([0; 16]);
    entry.extend(width.to_be_bytes());
    entry.extend(height.to_be_bytes());
    let mut stsz = 0u32.to_be_bytes().to_vec();
    stsz.extend(length.to_be_bytes());
    stsz.extend(1u32.to_be_bytes());
    let mut co64 = 0u32.to_be_bytes().to_vec();
    co64.extend(1u32.to_be_bytes());
    co64.extend(offset.to_be_bytes());
    let stbl = [bx(b"stsd", &entry), bx(b"stsz", &stsz), bx(b"co64", &co64)].concat();
    bx(b"trak", &bx(b"mdia", &bx(b"minf", &bx(b"stbl", &stbl))))
}

pub fn canon_meta(
    make: &'static str,
    model: &'static str,
    orientation: u16,
    size: Option<(u32, u32)>,
) -> Vec<u8> {
    let mut identity = Tiff::new(false);
    let entries = [
        identity.ascii(271, make),
        identity.ascii(272, model),
        identity.short(274, orientation),
    ];
    let first = identity.directory(&entries, 0);
    identity.first(first);
    let mut payload = CANON_UUID.to_vec();
    payload.extend(bx(b"CMT1", &identity.bytes));
    if let Some((width, height)) = size {
        let mut exif = Tiff::new(false);
        let entries = [exif.long(0xA002, width), exif.long(0xA003, height)];
        let first = exif.directory(&entries, 0);
        exif.first(first);
        payload.extend(bx(b"CMT2", &exif.bytes));
    }
    bx(b"uuid", &payload)
}

pub struct Cr3 {
    pub brand: &'static [u8; 4],
    pub meta: Vec<u8>,
    pub tracks: Vec<(u16, u16, Vec<u8>)>,
}

impl Cr3 {
    pub fn bytes(&self) -> Vec<u8> {
        let ftyp = bx(
            b"ftyp",
            &[self.brand.as_slice(), &[0, 0, 0, 1], b"crx isom"].concat(),
        );
        let build = |base: u64| {
            let mut at = base;
            let mut moov = self.meta.clone();
            let mut data = Vec::new();
            for (width, height, bytes) in &self.tracks {
                moov.extend(track(*width, *height, bytes.len() as u32, at));
                at += bytes.len() as u64;
                data.extend(bytes);
            }
            (bx(b"moov", &moov), data)
        };
        let (probe, _) = build(0);
        let base = (ftyp.len() + probe.len() + 8) as u64;
        let (moov, data) = build(base);
        [ftyp, moov, bx(b"mdat", &data)].concat()
    }
}
