#[derive(Default)]
pub struct Declared {
    pub width: u32,
    pub height: u32,
    pub bits: u16,
    pub samples: u16,
    pub rows_per_strip: u32,
    pub byte_count: u32,
    pub photometric: Option<u16>,
    pub tiled: bool,
    pub tags: Vec<(u16, Vec<u16>)>,
    pub omit: Vec<u16>,
    pub planar: Option<u16>,
}

struct Entry {
    tag: u16,
    long: bool,
    values: Vec<u32>,
}

fn short(tag: u16, values: Vec<u32>) -> Entry {
    Entry {
        tag,
        long: false,
        values,
    }
}

fn long(tag: u16, values: Vec<u32>) -> Entry {
    Entry {
        tag,
        long: true,
        values,
    }
}

pub fn declared_tiff(declared: &Declared, data: &[u8]) -> Vec<u8> {
    let strips = declared.height.div_ceil(declared.rows_per_strip) as usize;
    let photometric = declared
        .photometric
        .unwrap_or(if declared.samples == 1 { 1 } else { 2 });
    let mut entries = vec![
        long(256, vec![declared.width]),
        long(257, vec![declared.height]),
        short(258, vec![u32::from(declared.bits); declared.samples.into()]),
        short(259, vec![1]),
        short(262, vec![u32::from(photometric)]),
        long(273, vec![0; strips]),
        short(277, vec![u32::from(declared.samples)]),
        long(278, vec![declared.rows_per_strip]),
        long(279, vec![declared.byte_count; strips]),
        short(284, vec![u32::from(declared.planar.unwrap_or(1))]),
    ];
    if declared.tiled {
        entries.retain(|entry| ![278, 279, 273].contains(&entry.tag));
        entries.push(long(322, vec![declared.width]));
        entries.push(long(323, vec![declared.rows_per_strip]));
        let tiles = strips
            * if declared.planar == Some(2) {
                usize::from(declared.samples)
            } else {
                1
            };
        entries.push(long(324, vec![0; tiles]));
        entries.push(long(325, vec![declared.byte_count; tiles]));
    }
    entries.extend(
        declared
            .tags
            .iter()
            .map(|(tag, values)| short(*tag, values.iter().map(|v| u32::from(*v)).collect())),
    );
    entries.retain(|entry| !declared.omit.contains(&entry.tag));
    entries.sort_by_key(|entry| entry.tag);
    let size = |entry: &Entry| entry.values.len() * if entry.long { 4 } else { 2 };
    let spill_len: usize = entries
        .iter()
        .filter(|entry| size(entry) > 4)
        .map(size)
        .sum();
    let mut spill_at = 8 + 2 + 12 * entries.len() + 4;
    let data_at = (spill_at + spill_len) as u32;
    let mut ifd = Vec::new();
    let mut spill = Vec::new();
    ifd.extend((entries.len() as u16).to_le_bytes());
    for entry in &entries {
        let values: Vec<u32> = if entry.tag == 273 || entry.tag == 324 {
            vec![data_at; entry.values.len()]
        } else {
            entry.values.clone()
        };
        let raw: Vec<u8> = values
            .iter()
            .flat_map(|value| {
                if entry.long {
                    value.to_le_bytes().to_vec()
                } else {
                    (*value as u16).to_le_bytes().to_vec()
                }
            })
            .collect();
        ifd.extend(entry.tag.to_le_bytes());
        ifd.extend((if entry.long { 4u16 } else { 3u16 }).to_le_bytes());
        ifd.extend((values.len() as u32).to_le_bytes());
        if raw.len() > 4 {
            ifd.extend((spill_at as u32).to_le_bytes());
            spill_at += raw.len();
            spill.extend(raw);
        } else {
            let mut inline = raw;
            inline.resize(4, 0);
            ifd.extend(inline);
        }
    }
    ifd.extend([0; 4]);
    let mut out = b"II*\0".to_vec();
    out.extend(8u32.to_le_bytes());
    out.extend(ifd);
    out.extend(spill);
    out.extend(data);
    out
}
