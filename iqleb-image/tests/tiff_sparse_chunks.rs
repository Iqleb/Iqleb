use iqleb_image::{decode_from_memory, decode_from_path};

struct Entry {
    tag: u16,
    long: bool,
    values: Vec<u32>,
}

fn short(tag: u16, values: &[u32]) -> Entry {
    Entry {
        tag,
        long: false,
        values: values.to_vec(),
    }
}

fn long(tag: u16, values: &[u32]) -> Entry {
    Entry {
        tag,
        long: true,
        values: values.to_vec(),
    }
}

fn build(entries: &mut [Entry], data: &[u8]) -> Vec<u8> {
    entries.sort_by_key(|entry| entry.tag);
    let size = |entry: &Entry| entry.values.len() * if entry.long { 4 } else { 2 };
    let ifd_len = 2 + 12 * entries.len() + 4;
    let mut spill_at = 8 + ifd_len;
    let spill_end: usize = entries
        .iter()
        .filter(|entry| size(entry) > 4)
        .map(|entry| size(entry) + size(entry) % 2)
        .sum();
    let data_at = (spill_at + spill_end) as u32;
    for entry in entries.iter_mut() {
        if entry.tag == 273 || entry.tag == 324 {
            for value in entry.values.iter_mut().filter(|value| **value != u32::MAX) {
                *value += data_at;
            }
        }
    }
    let mut head = Vec::new();
    let mut spill: Vec<u8> = Vec::new();
    head.extend((entries.len() as u16).to_le_bytes());
    for entry in entries.iter() {
        head.extend(entry.tag.to_le_bytes());
        head.extend((if entry.long { 4u16 } else { 3u16 }).to_le_bytes());
        head.extend((entry.values.len() as u32).to_le_bytes());
        let mut raw = Vec::new();
        for value in &entry.values {
            let value = &if *value == u32::MAX { 0 } else { *value };
            if entry.long {
                raw.extend(value.to_le_bytes());
            } else {
                raw.extend((*value as u16).to_le_bytes());
            }
        }
        if raw.len() > 4 {
            head.extend((spill_at as u32).to_le_bytes());
            spill_at += raw.len();
            spill.extend(&raw);
        } else {
            raw.resize(4, 0);
            head.extend(raw);
        }
    }
    head.extend([0; 4]);
    let mut bytes = b"II*\0".to_vec();
    bytes.extend(8u32.to_le_bytes());
    bytes.extend(head);
    bytes.extend(spill);
    bytes.extend(data);
    bytes
}

type Sparse = Option<(usize, bool, bool)>;

fn chunked(tiled: bool, compression: u32, planar: bool, sparse: Sparse) -> Vec<u8> {
    let planes = if planar { 3 } else { 1 };
    let chunk_bytes = 256 * if planar { 1 } else { 3 };
    let chunks = 4 * planes;
    let mut offsets: Vec<u32> = (0..chunks)
        .map(|index| (index * chunk_bytes) as u32)
        .collect();
    let mut counts = vec![chunk_bytes as u32; chunks];
    if let Some((index, zero_offset, zero_count)) = sparse {
        if zero_offset {
            offsets[index] = u32::MAX;
        }
        if zero_count {
            counts[index] = 0;
        }
    }
    let mut entries = vec![
        short(256, &[32]),
        short(257, &[32]),
        short(258, &[8, 8, 8]),
        short(259, &[compression]),
        short(262, &[2]),
        short(277, &[3]),
        short(284, &[if planar { 2 } else { 1 }]),
    ];
    entries.extend(if tiled {
        vec![
            short(322, &[16]),
            short(323, &[16]),
            long(324, &offsets),
            long(325, &counts),
        ]
    } else {
        vec![short(278, &[8]), long(273, &offsets), long(279, &counts)]
    });
    build(&mut entries, &vec![0x55; chunks * chunk_bytes])
}

fn refusal(bytes: &[u8]) -> Vec<String> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sparse.tif");
    std::fs::write(&path, bytes).unwrap();
    vec![
        decode_from_path(&path).unwrap_err().to_string(),
        decode_from_memory(bytes).unwrap_err().to_string(),
    ]
}

const KINDS: [(bool, bool); 3] = [(true, true), (true, false), (false, true)];

#[test]
fn a_sparse_chunk_is_refused_by_name_for_every_layout_and_compression() {
    for (tiled, name, last) in [(true, "tile", 3), (false, "strip", 2)] {
        for compression in [1, 5, 7, 8, 32773, 32946] {
            for planar in [false, true] {
                for index in [0, last] {
                    for (zero_offset, zero_count) in KINDS {
                        let sparse = Some((index, zero_offset, zero_count));
                        let named = format!(
                            "{name} {} of {} is sparse",
                            index + 1,
                            if planar { 12 } else { 4 }
                        );
                        for text in refusal(&chunked(tiled, compression, planar, sparse)) {
                            assert!(text.contains(&named), "{compression} {planar}: {text}");
                            assert!(text.contains("page 1 uses a TIFF variant"), "{text}");
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn a_page_without_a_sparse_chunk_is_not_refused_as_sparse() {
    for bytes in [
        chunked(true, 1, false, None),
        chunked(false, 1, false, None),
        chunked(false, 1, true, None),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("dense.tif");
        std::fs::write(&path, &bytes).unwrap();
        for result in [decode_from_path(&path), decode_from_memory(&bytes)] {
            assert_eq!(result.unwrap().width(), 32);
        }
    }
}

#[test]
fn a_sparse_strip_is_refused_when_the_byte_counts_are_missing() {
    let mut entries = vec![
        short(256, &[32]),
        short(257, &[32]),
        short(258, &[8, 8, 8]),
        short(259, &[1]),
        short(262, &[2]),
        short(277, &[3]),
        short(278, &[8]),
        long(273, &[u32::MAX, 768, 1536, 2304]),
    ];
    let bytes = build(&mut entries, &[0x55; 3072]);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("derived.tif");
    std::fs::write(&path, &bytes).unwrap();
    let text = decode_from_path(&path).unwrap_err().to_string();
    assert!(text.contains("strip 1 of 4 is sparse"), "{text}");
}

#[test]
fn a_sparse_chunk_refusal_states_its_whole_sentence() {
    let strip = chunked(false, 1, false, Some((0, true, false)));
    let tile = chunked(true, 1, false, Some((3, false, true)));
    for text in refusal(&strip) {
        assert!(
            text.ends_with(
                "page 1 uses a TIFF variant Iqleb can't read (strip 1 of 4 is sparse, with no data stored).",
            ),
            "{text}"
        );
    }
    for text in refusal(&tile) {
        assert!(
            text.ends_with(
                "page 1 uses a TIFF variant Iqleb can't read (tile 4 of 4 is sparse, with no data stored).",
            ),
            "{text}"
        );
    }
}
