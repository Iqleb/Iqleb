use std::path::{Path, PathBuf};

use iqleb_image::{decode_frame, decode_frames, frame_count, read_header_from_path, ImageError};

const WIDTH: u32 = 4;
const HEIGHT: u32 = 2;
const PAST_END: u64 = 10_000_000;

#[derive(Clone, Copy)]
struct Flavor {
    big_endian: bool,
    bigtiff: bool,
}

const FLAVORS: [Flavor; 4] = [
    Flavor {
        big_endian: false,
        bigtiff: false,
    },
    Flavor {
        big_endian: true,
        bigtiff: false,
    },
    Flavor {
        big_endian: false,
        bigtiff: true,
    },
    Flavor {
        big_endian: true,
        bigtiff: true,
    },
];

#[derive(Clone, Copy)]
struct Strips {
    counts: bool,
    rows_per_strip: u32,
    compression: u16,
}

const WHOLE: Strips = Strips {
    counts: true,
    rows_per_strip: HEIGHT,
    compression: 1,
};

type Rgba = (u32, u32, Vec<u8>);

fn pixels(page: usize) -> Vec<u8> {
    (0..WIDTH * HEIGHT)
        .map(|i| (page as u32 * 16 + i) as u8)
        .collect()
}

fn expected_rgba(page: usize) -> Rgba {
    let grey = pixels(page);
    (
        WIDTH,
        HEIGHT,
        grey.iter().flat_map(|&g| [g, g, g, 255]).collect(),
    )
}

impl Flavor {
    fn short(self, value: u16) -> Vec<u8> {
        if self.big_endian {
            value.to_be_bytes().to_vec()
        } else {
            value.to_le_bytes().to_vec()
        }
    }

    fn long(self, value: u32) -> Vec<u8> {
        if self.big_endian {
            value.to_be_bytes().to_vec()
        } else {
            value.to_le_bytes().to_vec()
        }
    }

    fn offset(self, value: u64) -> Vec<u8> {
        match (self.bigtiff, self.big_endian) {
            (false, _) => self.long(value as u32),
            (true, true) => value.to_be_bytes().to_vec(),
            (true, false) => value.to_le_bytes().to_vec(),
        }
    }

    fn field(self) -> usize {
        if self.bigtiff {
            8
        } else {
            4
        }
    }

    fn entry(self, tag: u16, kind: u16, count: u64, value: &[u8]) -> Vec<u8> {
        let mut entry = self.short(tag);
        entry.extend(self.short(kind));
        entry.extend(self.offset(count));
        entry.extend(value);
        entry.resize(4 + 2 * self.field(), 0);
        entry
    }
}

struct Built {
    bytes: Vec<u8>,
    ifds: Vec<usize>,
    next_at: Vec<usize>,
}

fn build(flavor: Flavor, pages: usize, strips: Strips) -> Built {
    build_each(flavor, pages, |_| strips)
}

fn build_each(flavor: Flavor, pages: usize, strips_of: impl Fn(usize) -> Strips) -> Built {
    let mut bytes = if flavor.big_endian {
        b"MM".to_vec()
    } else {
        b"II".to_vec()
    };
    bytes.extend(flavor.short(if flavor.bigtiff { 43 } else { 42 }));
    if flavor.bigtiff {
        bytes.extend(flavor.short(8));
        bytes.extend(flavor.short(0));
    }
    let first_at = bytes.len();
    bytes.extend(flavor.offset(0));
    let mut ifds = Vec::new();
    let mut next_at = Vec::new();
    for page in 0..pages {
        let strips = strips_of(page);
        let strip_count = HEIGHT.div_ceil(strips.rows_per_strip) as usize;
        let entries = 8 + usize::from(strips.counts);
        let ifd = bytes.len();
        let count_bytes = if flavor.bigtiff { 8 } else { 2 };
        let entry_bytes = 4 + 2 * flavor.field();
        let table = ifd + count_bytes + entries * entry_bytes + flavor.field();
        let pixel_data = pixels(page);
        let arrays = table + pixel_data.len();
        let chunk = (WIDTH * strips.rows_per_strip) as usize;
        let strip_offsets: Vec<u64> = (0..strip_count)
            .map(|i| (table + i * chunk) as u64)
            .collect();
        let strip_counts: Vec<u64> = (0..strip_count)
            .map(|i| (pixel_data.len() - i * chunk).min(chunk) as u64)
            .collect();
        let mut spilled = Vec::new();
        let mut array = |values: &[u64]| -> Vec<u8> {
            let packed: Vec<u8> = values.iter().flat_map(|&v| flavor.long(v as u32)).collect();
            if packed.len() <= flavor.field() {
                packed
            } else {
                let at = arrays + spilled.len();
                spilled.extend(&packed);
                flavor.offset(at as u64)
            }
        };
        let mut list = vec![
            flavor.entry(256, 3, 1, &flavor.short(WIDTH as u16)),
            flavor.entry(257, 3, 1, &flavor.short(HEIGHT as u16)),
            flavor.entry(258, 3, 1, &flavor.short(8)),
            flavor.entry(259, 3, 1, &flavor.short(strips.compression)),
            flavor.entry(262, 3, 1, &flavor.short(1)),
            flavor.entry(273, 4, strip_count as u64, &array(&strip_offsets)),
            flavor.entry(277, 3, 1, &flavor.short(1)),
            flavor.entry(278, 4, 1, &flavor.long(strips.rows_per_strip)),
        ];
        if strips.counts {
            list.push(flavor.entry(279, 4, strip_count as u64, &array(&strip_counts)));
        }
        list.sort_by_key(|entry| {
            if flavor.big_endian {
                u16::from_be_bytes([entry[0], entry[1]])
            } else {
                u16::from_le_bytes([entry[0], entry[1]])
            }
        });
        if flavor.bigtiff {
            bytes.extend(flavor.offset(entries as u64));
        } else {
            bytes.extend(flavor.short(entries as u16));
        }
        bytes.extend(list.concat());
        next_at.push(bytes.len());
        bytes.extend(flavor.offset(0));
        bytes.extend(&pixel_data);
        bytes.extend(&spilled);
        ifds.push(ifd);
    }
    let first = flavor.offset(ifds[0] as u64);
    bytes[first_at..first_at + first.len()].copy_from_slice(&first);
    for (page, pair) in ifds.windows(2).enumerate() {
        set_next(&mut bytes, flavor, next_at[page], pair[1] as u64);
    }
    Built {
        bytes,
        ifds,
        next_at,
    }
}

fn set_next(bytes: &mut [u8], flavor: Flavor, at: usize, next: u64) {
    let next = flavor.offset(next);
    bytes[at..at + next.len()].copy_from_slice(&next);
}

fn garbage_directory(flavor: Flavor, entries: u64, tail: usize) -> Vec<u8> {
    let mut directory = if flavor.bigtiff {
        flavor.offset(entries)
    } else {
        flavor.short(entries as u16)
    };
    directory.resize(directory.len() + tail, 0);
    directory
}

fn write(bytes: &[u8]) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("pages.tif");
    std::fs::write(&path, bytes).unwrap();
    (dir, path)
}

fn decoded_pages(path: &Path) -> Vec<Result<Rgba, ImageError>> {
    let mut pages = Vec::new();
    decode_frames(path, |page| {
        pages.push(page.map(|image| image.to_rgba8()));
        true
    })
    .unwrap();
    pages
}

fn assert_pages_before_the_defect(path: &Path, good: usize) {
    assert_eq!(frame_count(path).unwrap(), good, "frame count");
    let header = read_header_from_path(path).unwrap();
    assert_eq!((header.width, header.height), (WIDTH, HEIGHT));
    for page in 0..good {
        let image = decode_frame(path, page).unwrap();
        assert_eq!(image.to_rgba8(), expected_rgba(page), "page {page}");
    }
}

fn assert_truncated(error: &ImageError) {
    let ImageError::InvalidImage { source, .. } = error else {
        panic!("{error}");
    };
    assert!(
        iqleb_image::decode_failure_text(source).contains("file is truncated"),
        "{error}"
    );
}

#[test]
fn a_next_directory_offset_past_the_end_of_the_file_ends_the_chain() {
    for flavor in FLAVORS {
        let mut built = build(flavor, 1, WHOLE);
        set_next(&mut built.bytes, flavor, built.next_at[0], PAST_END);
        let (_dir, path) = write(&built.bytes);
        assert_pages_before_the_defect(&path, 1);
        let pages = decoded_pages(&path);
        assert_eq!(pages.len(), 1);
        assert_eq!(pages[0].as_ref().unwrap(), &expected_rgba(0));
    }
}

#[test]
fn a_next_directory_offset_that_loops_back_ends_the_chain_without_losing_a_page() {
    for flavor in FLAVORS {
        for (pages, from, back_to) in [(1, 0, 0), (2, 1, 1), (3, 2, 1), (3, 2, 0), (3, 1, 0)] {
            let mut built = build(flavor, pages, WHOLE);
            let target = built.ifds[back_to] as u64;
            set_next(&mut built.bytes, flavor, built.next_at[from], target);
            let (_dir, path) = write(&built.bytes);
            assert_pages_before_the_defect(&path, from + 1);
        }
    }
}

#[test]
fn a_garbage_directory_after_the_first_page_is_one_damaged_page() {
    for flavor in FLAVORS {
        for (entries, tail) in [(0u64, 0usize), (60_000, 20), (100, 30), (1, 0)] {
            let mut built = build(flavor, 1, WHOLE);
            let at = built.bytes.len() as u64;
            built.bytes.extend(garbage_directory(flavor, entries, tail));
            set_next(&mut built.bytes, flavor, built.next_at[0], at);
            let (_dir, path) = write(&built.bytes);
            assert_eq!(frame_count(&path).unwrap(), 2);
            let header = read_header_from_path(&path).unwrap();
            assert_eq!((header.width, header.height), (WIDTH, HEIGHT));
            let pages = decoded_pages(&path);
            assert_eq!(pages.len(), 2);
            assert_eq!(pages[0].as_ref().unwrap(), &expected_rgba(0));
            match &pages[1] {
                Err(ImageError::UnsupportedTiffPage { page: 2, .. }) => {}
                other => panic!("{other:?}"),
            }
            assert!(matches!(
                decode_frame(&path, 1),
                Err(ImageError::UnsupportedTiffPage { page: 2, .. })
            ));
        }
    }
}

#[test]
fn a_garbage_third_directory_leaves_the_first_two_pages_and_reports_one_damaged_page() {
    for flavor in FLAVORS {
        let mut built = build(flavor, 2, WHOLE);
        let at = built.bytes.len() as u64;
        built.bytes.extend(garbage_directory(flavor, 60_000, 20));
        set_next(&mut built.bytes, flavor, built.next_at[1], at);
        let (_dir, path) = write(&built.bytes);
        assert_eq!(frame_count(&path).unwrap(), 3);
        let pages = decoded_pages(&path);
        assert_eq!(pages.len(), 3);
        assert_eq!(pages[0].as_ref().unwrap(), &expected_rgba(0));
        assert_eq!(pages[1].as_ref().unwrap(), &expected_rgba(1));
        assert!(matches!(
            &pages[2],
            Err(ImageError::UnsupportedTiffPage { page: 3, .. })
        ));
    }
}

#[test]
fn the_defect_ends_the_chain_whatever_page_it_follows() {
    for flavor in FLAVORS {
        for pages in [2usize, 3, 10] {
            for after in 0..pages {
                let mut built = build(flavor, pages, WHOLE);
                set_next(&mut built.bytes, flavor, built.next_at[after], PAST_END);
                let (_dir, path) = write(&built.bytes);
                assert_pages_before_the_defect(&path, after + 1);
                assert_eq!(decoded_pages(&path).len(), after + 1);
            }
        }
    }
}

#[test]
fn a_page_without_strip_byte_counts_is_read_from_its_geometry() {
    for flavor in FLAVORS {
        for rows_per_strip in [HEIGHT, 1] {
            let strips = Strips {
                counts: false,
                rows_per_strip,
                compression: 1,
            };
            for pages in [1, 3] {
                let built = build(flavor, pages, strips);
                let (_dir, path) = write(&built.bytes);
                assert_pages_before_the_defect(&path, pages);
                let decoded = decoded_pages(&path);
                assert_eq!(decoded.len(), pages);
                assert!(decoded.iter().all(Result::is_ok));
            }
        }
    }
}

#[test]
fn a_compressed_page_without_strip_byte_counts_is_refused_by_name() {
    for flavor in FLAVORS {
        let strips = Strips {
            counts: false,
            rows_per_strip: HEIGHT,
            compression: 8,
        };
        let (_dir, path) = write(&build(flavor, 1, strips).bytes);
        let error = decode_frame(&path, 0).unwrap_err();
        let message = error.to_string();
        assert!(
            matches!(error, ImageError::UnsupportedTiffPage { page: 1, .. }),
            "{message}"
        );
        assert!(message.contains("byte counts are missing"), "{message}");
        assert!(!message.contains("other combination"), "{message}");
    }
}

#[test]
fn a_truncated_strip_is_still_reported_as_truncated() {
    for flavor in FLAVORS {
        for counts in [true, false] {
            let strips = Strips { counts, ..WHOLE };
            let mut bytes = build(flavor, 1, strips).bytes;
            bytes.truncate(bytes.len() - 4);
            let (_dir, path) = write(&bytes);
            let error = decode_frame(&path, 0).unwrap_err();
            assert_truncated(&error);
        }
    }
}

#[test]
fn strip_offsets_past_the_end_of_the_file_without_byte_counts_are_truncated() {
    let flavor = FLAVORS[0];
    let mut built = build(
        flavor,
        1,
        Strips {
            counts: false,
            ..WHOLE
        },
    );
    let strip_offsets_value = built.ifds[0] + 2 + 5 * 12 + 8;
    set_next(&mut built.bytes, flavor, strip_offsets_value, PAST_END);
    let (_dir, path) = write(&built.bytes);
    let error = decode_frame(&path, 0).unwrap_err();
    assert_truncated(&error);
}

#[test]
fn a_long_chain_is_walked_to_its_end() {
    let flavor = FLAVORS[0];
    let mut built = build(flavor, 2_000, WHOLE);
    let last = built.next_at.len() - 1;
    let first = built.ifds[0] as u64;
    set_next(&mut built.bytes, flavor, built.next_at[last], first);
    let (_dir, path) = write(&built.bytes);
    assert_eq!(frame_count(&path).unwrap(), 2_000);
}

const COMPRESSED_WITHOUT_COUNTS: Strips = Strips {
    counts: false,
    rows_per_strip: HEIGHT,
    compression: 5,
};

#[test]
fn a_later_compressed_page_without_byte_counts_is_refused_by_name_and_the_others_convert() {
    for flavor in FLAVORS {
        let built = build_each(flavor, 3, |page| {
            if page == 1 {
                COMPRESSED_WITHOUT_COUNTS
            } else {
                WHOLE
            }
        });
        let (_dir, path) = write(&built.bytes);
        assert_eq!(frame_count(&path).unwrap(), 3);
        assert_eq!(decode_frame(&path, 0).unwrap().to_rgba8(), expected_rgba(0));
        assert_eq!(decode_frame(&path, 2).unwrap().to_rgba8(), expected_rgba(2));
        let pages = decoded_pages(&path);
        assert_eq!(pages.len(), 3);
        assert!(pages[0].is_ok() && pages[2].is_ok());
        let second = pages.into_iter().nth(1).unwrap().unwrap_err();
        for refused in [decode_frame(&path, 1).unwrap_err(), second] {
            let message = refused.to_string();
            assert!(
                matches!(refused, ImageError::UnsupportedTiffPage { page: 2, .. }),
                "{message}"
            );
            assert!(message.contains("byte counts are missing"), "{message}");
        }
    }
}

#[test]
fn a_compressed_first_page_without_byte_counts_leaves_the_later_pages_convertible() {
    for flavor in FLAVORS {
        let built = build_each(flavor, 3, |page| {
            if page == 0 {
                COMPRESSED_WITHOUT_COUNTS
            } else {
                WHOLE
            }
        });
        let (_dir, path) = write(&built.bytes);
        assert_eq!(frame_count(&path).unwrap(), 3);
        let header = read_header_from_path(&path).unwrap();
        assert_eq!((header.width, header.height), (WIDTH, HEIGHT));
        assert_eq!(decode_frame(&path, 1).unwrap().to_rgba8(), expected_rgba(1));
        let pages = decoded_pages(&path);
        let message = pages[0].as_ref().unwrap_err().to_string();
        assert!(
            matches!(
                pages[0],
                Err(ImageError::UnsupportedTiffPage { page: 1, .. })
            ),
            "{message}"
        );
        assert!(message.contains("byte counts are missing"), "{message}");
        assert!(!message.contains("other combination"), "{message}");
    }
}
