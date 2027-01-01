#[path = "support/animation_fixtures.rs"]
#[allow(dead_code)]
mod animation_fixtures;
#[allow(dead_code)]
#[path = "support/icc_fixtures.rs"]
mod icc_fixtures;

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard};

use animation_fixtures::{png_chunk as chunk, zlib_stored};
use icc_fixtures::rgb_profile;
use iqleb_image::{
    decode_frame, decode_from_memory, decode_from_path, frame_count, read_header_from_path,
};

struct Counting;

static CURRENT: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);
static TOTAL: AtomicUsize = AtomicUsize::new(0);
static SERIAL: Mutex<()> = Mutex::new(());

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let pointer = System.alloc(layout);
        if !pointer.is_null() {
            TOTAL.fetch_add(layout.size(), Ordering::SeqCst);
            let now = CURRENT.fetch_add(layout.size(), Ordering::SeqCst) + layout.size();
            PEAK.fetch_max(now, Ordering::SeqCst);
        }
        pointer
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        CURRENT.fetch_sub(layout.size(), Ordering::SeqCst);
        System.dealloc(pointer, layout);
    }

    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let moved = System.realloc(pointer, layout, new_size);
        if !moved.is_null() {
            TOTAL.fetch_add(new_size, Ordering::SeqCst);
            let now = CURRENT.fetch_add(new_size, Ordering::SeqCst) - layout.size() + new_size;
            PEAK.fetch_max(now, Ordering::SeqCst);
        }
        moved
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

const SIGNATURE: [u8; 8] = *b"\x89PNG\r\n\x1a\n";
const MAX_PROFILE_BYTES: usize = 1024 * 1024;
const PEAK_BUDGET: usize = 24 * 1024 * 1024;

fn serial() -> MutexGuard<'static, ()> {
    SERIAL
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn peak_during<T>(work: impl FnOnce() -> T) -> (T, usize) {
    let start = CURRENT.load(Ordering::SeqCst);
    PEAK.store(start, Ordering::SeqCst);
    let value = work();
    (value, PEAK.load(Ordering::SeqCst) - start)
}

struct Bits {
    bytes: Vec<u8>,
    used: u32,
}

impl Bits {
    fn push(&mut self, bit: u32) {
        if self.used.is_multiple_of(8) {
            self.bytes.push(0);
        }
        *self.bytes.last_mut().unwrap() |= (bit as u8) << (self.used % 8);
        self.used += 1;
    }

    fn code(&mut self, value: u32, width: u32) {
        for shift in (0..width).rev() {
            self.push((value >> shift) & 1);
        }
    }
}

fn zero_bomb(matches: usize) -> (Vec<u8>, usize) {
    let mut bits = Bits {
        bytes: Vec::new(),
        used: 0,
    };
    bits.push(1);
    bits.push(1);
    bits.push(0);
    bits.code(0x30, 8);
    for _ in 0..matches {
        bits.code(0xC5, 8);
        bits.code(0, 5);
    }
    bits.code(0, 7);
    let inflated = 1 + 258 * matches;
    let adler = (((inflated % 65_521) as u32) << 16) | 1;
    let mut out = vec![0x78, 0x01];
    out.extend_from_slice(&bits.bytes);
    out.extend_from_slice(&adler.to_be_bytes());
    (out, inflated)
}

fn png_with(before_image_data: &[Vec<u8>]) -> Vec<u8> {
    let header = [
        &4u32.to_be_bytes()[..],
        &4u32.to_be_bytes(),
        &[8, 2, 0, 0, 0],
    ]
    .concat();
    let row = [&[0u8][..], &[0x80; 12]].concat();
    let mut out = SIGNATURE.to_vec();
    out.extend(chunk(b"IHDR", &header));
    for extra in before_image_data {
        out.extend_from_slice(extra);
    }
    out.extend(chunk(b"IDAT", &zlib_stored(&row.repeat(4))));
    out.extend(chunk(b"IEND", &[]));
    out
}

fn iccp(compressed: &[u8]) -> Vec<u8> {
    chunk(b"iCCP", &[b"x\0\0".as_slice(), compressed].concat())
}

fn bomb_png(inflated_mib: usize) -> Vec<u8> {
    let (compressed, inflated) = zero_bomb((inflated_mib << 20).div_ceil(258));
    assert!(inflated >= inflated_mib << 20);
    png_with(&[iccp(&compressed)])
}

fn padded(length: usize) -> Vec<u8> {
    let mut profile = rgb_profile();
    profile.resize(length, 0);
    profile[..4].copy_from_slice(&(length as u32).to_be_bytes());
    profile
}

#[test]
fn the_fixture_bomb_inflates_far_past_its_size() {
    let _serial = serial();
    let input = bomb_png(256);
    assert!(input.len() < 2_000_000, "{}", input.len());
}

#[test]
fn a_bomb_profile_in_memory_is_dropped_without_inflating_it() {
    let _serial = serial();
    let input = bomb_png(256);
    let (decoded, peak) = peak_during(|| decode_from_memory(&input).unwrap());
    assert_eq!(decoded.icc_profile(), None);
    assert!(peak < PEAK_BUDGET, "peak {peak} bytes");
}

#[test]
fn a_bomb_profile_from_a_path_is_dropped_without_inflating_it() {
    let _serial = serial();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("bomb.png");
    std::fs::write(&path, bomb_png(256)).unwrap();

    let (decoded, peak) = peak_during(|| decode_from_path(&path).unwrap());
    assert_eq!(decoded.icc_profile(), None);
    assert!(peak < PEAK_BUDGET, "decode peak {peak} bytes");

    let (header, peak) = peak_during(|| read_header_from_path(&path).unwrap());
    assert_eq!((header.width, header.height), (4, 4));
    assert!(peak < PEAK_BUDGET, "header peak {peak} bytes");

    let (count, peak) = peak_during(|| frame_count(&path).unwrap());
    assert_eq!(count, 1);
    assert!(peak < PEAK_BUDGET, "frame count peak {peak} bytes");

    let (frame, peak) = peak_during(|| decode_frame(&path, 0).unwrap());
    assert_eq!(frame.icc_profile(), None);
    assert!(peak < PEAK_BUDGET, "frame peak {peak} bytes");
}

#[test]
fn a_second_profile_chunk_cannot_slip_past_a_dropped_bomb() {
    let _serial = serial();
    let (compressed, _) = zero_bomb((256usize << 20).div_ceil(258));
    let input = png_with(&[iccp(&compressed), iccp(&compressed)]);
    let (decoded, peak) = peak_during(|| decode_from_memory(&input).unwrap());
    assert_eq!(decoded.icc_profile(), None);
    assert!(peak < PEAK_BUDGET, "peak {peak} bytes");
}

#[test]
fn a_profile_exactly_at_the_limit_is_kept_byte_for_byte() {
    let _serial = serial();
    let profile = padded(MAX_PROFILE_BYTES);
    let input = png_with(&[iccp(&zlib_stored(&profile))]);
    let decoded = decode_from_memory(&input).unwrap();
    assert_eq!(decoded.icc_profile(), Some(&profile[..]));
}

#[test]
fn a_profile_one_byte_past_the_limit_is_dropped() {
    let _serial = serial();
    let profile = padded(MAX_PROFILE_BYTES + 1);
    let input = png_with(&[iccp(&zlib_stored(&profile))]);
    let decoded = decode_from_memory(&input).unwrap();
    assert_eq!(decoded.icc_profile(), None);
}

#[test]
fn a_profile_followed_by_trailing_bytes_in_its_chunk_decodes_as_before() {
    let _serial = serial();
    let profile = rgb_profile();
    let clean = png_with(&[iccp(&zlib_stored(&profile))]);
    let trailing = png_with(&[iccp(&[zlib_stored(&profile), vec![0xAB; 64]].concat())]);
    let expected = decode_from_memory(&clean).unwrap();
    assert_eq!(expected.icc_profile(), Some(&profile[..]));
    let decoded = decode_from_memory(&trailing).unwrap();
    assert_eq!(decoded.icc_profile(), expected.icc_profile());
}

#[test]
fn many_profile_chunks_cost_one_probe_not_one_each() {
    let _serial = serial();
    let (compressed, _) = zero_bomb((1usize << 20).div_ceil(258));
    let chunks = vec![iccp(&compressed); 2_000];
    let input = png_with(&chunks);
    let start = TOTAL.load(Ordering::SeqCst);
    let decoded = decode_from_memory(&input).unwrap();
    let allocated = TOTAL.load(Ordering::SeqCst) - start;
    assert_eq!(decoded.icc_profile(), None);
    assert!(allocated < PEAK_BUDGET, "allocated {allocated} bytes");
}
