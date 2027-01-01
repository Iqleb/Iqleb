#[path = "common/peak_alloc.rs"]
mod peak_alloc;

use peak_alloc::{peak_of, ReallocTrackingAllocator};
use std::io::Write;
use std::sync::Mutex;

use brotli::enc::BrotliEncoderParams;
use flate2::write::ZlibEncoder;
use flate2::Compression;
use iqleb_core::font::{
    read_collection, read_font, read_member, write_font, FontFormat, FontLimits,
};

#[global_allocator]
static ALLOCATOR: ReallocTrackingAllocator = ReallocTrackingAllocator;

static SERIAL: Mutex<()> = Mutex::new(());

const MIB: usize = 1 << 20;
const N: usize = 256 * 1024;

fn zlib(data: &[u8]) -> Vec<u8> {
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::fast());
    encoder.write_all(data).unwrap();
    encoder.finish().unwrap()
}

fn brotli(data: &[u8]) -> Vec<u8> {
    let params = BrotliEncoderParams {
        quality: 1,
        lgwin: 22,
        ..BrotliEncoderParams::default()
    };
    let mut out = Vec::new();
    {
        let mut writer = brotli::CompressorWriter::with_params(&mut out, 4096, &params);
        writer.write_all(data).unwrap();
        writer.flush().unwrap();
    }
    out
}

fn woff_file(stored: &[u8], original: u32) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(b"wOFF");
    out.extend_from_slice(&0x0001_0000_u32.to_be_bytes());
    out.extend_from_slice(&((64 + stored.len().next_multiple_of(4)) as u32).to_be_bytes());
    out.extend_from_slice(&1_u16.to_be_bytes());
    out.extend_from_slice(&[0; 2]);
    out.extend_from_slice(&original.to_be_bytes());
    out.extend_from_slice(&[0; 24]);
    out.extend_from_slice(b"abcd");
    out.extend_from_slice(&64_u32.to_be_bytes());
    out.extend_from_slice(&(stored.len() as u32).to_be_bytes());
    out.extend_from_slice(&original.to_be_bytes());
    out.extend_from_slice(&[0; 4]);
    out.extend_from_slice(stored);
    out.resize(64 + stored.len().next_multiple_of(4), 0);
    out
}

fn woff2_file(stream: &[u8], original: u32) -> Vec<u8> {
    let packed = brotli(stream);
    let mut directory = vec![63];
    directory.extend_from_slice(b"abcd");
    let mut groups = vec![(original & 0x7F) as u8];
    let mut rest = original >> 7;
    while rest > 0 {
        groups.push((rest & 0x7F) as u8 | 0x80);
        rest >>= 7;
    }
    groups.reverse();
    directory.extend_from_slice(&groups);
    let mut out = Vec::new();
    out.extend_from_slice(b"wOF2");
    out.extend_from_slice(&0x0001_0000_u32.to_be_bytes());
    out.extend_from_slice(&[0; 4]);
    out.extend_from_slice(&1_u16.to_be_bytes());
    out.extend_from_slice(&[0; 2]);
    out.extend_from_slice(&original.to_be_bytes());
    out.extend_from_slice(&(packed.len() as u32).to_be_bytes());
    out.extend_from_slice(&[0; 24]);
    out.extend_from_slice(&directory);
    out.extend_from_slice(&packed);
    out.resize(out.len().next_multiple_of(4), 0);
    let length = out.len() as u32;
    out[8..12].copy_from_slice(&length.to_be_bytes());
    out
}

fn noise(length: usize) -> Vec<u8> {
    let mut state = 0x9E37_79B9_u32;
    (0..length)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            (state >> 24) as u8
        })
        .collect()
}

fn sfnt_file(table: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&0x0001_0000_u32.to_be_bytes());
    out.extend_from_slice(&1_u16.to_be_bytes());
    out.extend_from_slice(&[0; 6]);
    out.extend_from_slice(b"abcd");
    out.extend_from_slice(&[0; 4]);
    out.extend_from_slice(&28_u32.to_be_bytes());
    out.extend_from_slice(&(table.len() as u32).to_be_bytes());
    out.extend_from_slice(table);
    out
}

#[test]
fn a_bomb_declared_small_never_holds_more_than_the_reader_buffers() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let zeros = vec![0_u8; 32 * MIB];
    let zlib_bomb = woff_file(&zlib(&zeros), 1024);
    let brotli_bomb = woff2_file(&zeros, 1024);
    drop(zeros);
    assert!(zlib_bomb.len() < 8 * MIB && brotli_bomb.len() < 8 * MIB);
    for bomb in [&zlib_bomb, &brotli_bomb] {
        let (result, peak) = peak_of(|| read_font(bomb, &FontLimits::default()));
        assert!(result.is_err());
        assert!(peak < 16 * MIB, "peak {peak}");
    }
}

#[test]
fn a_table_declared_at_the_limit_with_a_tiny_stream_allocates_in_proportion_to_the_stream() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let zeros = vec![0_u8; 64 * 1024];
    let declared = (127 * MIB) as u32;
    let zlib_lie = woff_file(&zlib(&zeros), declared);
    let brotli_lie = woff2_file(&zeros, declared);
    for lie in [&zlib_lie, &brotli_lie] {
        let (result, peak) = peak_of(|| read_font(lie, &FontLimits::default()));
        assert!(result.is_err());
        assert!(peak < 16 * MIB, "peak {peak}");
    }
}

#[test]
fn reading_holds_at_most_a_fixed_multiple_of_the_input_at_n_and_eight_n() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let limits = FontLimits::default();
    for size in [N, 8 * N] {
        let table = noise(size);
        let files = [
            sfnt_file(&table),
            woff_file(&table, size as u32),
            woff2_file(&table, size as u32),
        ];
        for file in &files {
            let (font, peak) = peak_of(|| read_font(file, &limits).unwrap());
            drop(font);
            assert!(
                peak <= 3 * file.len() + 8 * MIB,
                "{size}: peak {peak} for {} bytes",
                file.len()
            );
        }
    }
}

#[test]
fn writing_grows_by_no_more_than_eight_fold_from_n_to_eight_n() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let limits = FontLimits::default();
    for to in [FontFormat::Woff, FontFormat::Woff2, FontFormat::Ttf] {
        let measure = |size: usize| {
            let table = noise(size);
            let file = sfnt_file(&table);
            let (_, font) = read_font(&file, &limits).unwrap();
            peak_of(|| write_font(&font, to).unwrap()).1
        };
        let (small, large) = (measure(N), measure(8 * N));
        assert!(
            large <= 8 * small.max(MIB),
            "{to:?}: {small} at N, {large} at 8N"
        );
    }
}

fn collection_file(members: usize, table: &[u8]) -> Vec<u8> {
    let directory = 12 + 4 * members;
    let data_at = directory + members * 28;
    let mut out = Vec::new();
    out.extend_from_slice(b"ttcf");
    out.extend_from_slice(&[0, 1, 0, 0]);
    out.extend_from_slice(&(members as u32).to_be_bytes());
    for index in 0..members {
        out.extend_from_slice(&((directory + index * 28) as u32).to_be_bytes());
    }
    for _ in 0..members {
        out.extend_from_slice(&0x0001_0000_u32.to_be_bytes());
        out.extend_from_slice(&1_u16.to_be_bytes());
        out.extend_from_slice(&[0; 6]);
        out.extend_from_slice(b"abcd");
        out.extend_from_slice(&[0; 4]);
        out.extend_from_slice(&(data_at as u32).to_be_bytes());
        out.extend_from_slice(&(table.len() as u32).to_be_bytes());
    }
    out.extend_from_slice(table);
    out
}

fn eot_file(font: &[u8], flags: u32) -> Vec<u8> {
    let mut body = vec![0_u8; 20];
    body[18..20].copy_from_slice(&[0x4C, 0x50]);
    body.extend_from_slice(&[0; 44 + 2 + 2 + 12 + 2 + 2]);
    let total = 16 + body.len() + font.len();
    let mut out = Vec::new();
    out.extend_from_slice(&(total as u32).to_le_bytes());
    out.extend_from_slice(&(font.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x0002_0001_u32.to_le_bytes());
    out.extend_from_slice(&flags.to_le_bytes());
    out.extend_from_slice(&body);
    out.extend_from_slice(font);
    out
}

#[test]
fn reading_an_eot_or_every_collection_member_stays_within_a_fixed_multiple_of_the_input() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let limits = FontLimits::default();
    for size in [N, 8 * N] {
        let table = noise(size);
        for flags in [0, 0x1000_0000] {
            let mut font = sfnt_file(&table);
            if flags != 0 {
                font.iter_mut().for_each(|byte| *byte ^= 0x50);
            }
            let file = eot_file(&font, flags);
            let (parsed, peak) = peak_of(|| read_font(&file, &limits).unwrap());
            drop(parsed);
            assert!(peak <= 4 * file.len() + 8 * MIB, "eot {size}: peak {peak}");
        }
        let file = collection_file(4, &table);
        let ((), peak) = peak_of(|| {
            let collection = read_collection(&file, &limits).unwrap();
            for index in 0..collection.len() {
                drop(read_member(&file, &collection, index, &limits).unwrap());
            }
        });
        assert!(
            peak <= 3 * file.len() + 8 * MIB,
            "collection {size}: peak {peak}"
        );
    }
}

#[test]
fn a_collection_declaring_gigabytes_of_shared_output_is_refused_without_allocating_it() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let file = collection_file(256, &vec![0_u8; 17 * MIB]);
    let (result, peak) = peak_of(|| read_collection(&file, &FontLimits::default()));
    assert!(result.is_err());
    assert!(peak < MIB, "peak {peak}");
}

#[test]
fn hostile_collection_and_eot_counts_allocate_nothing_in_proportion_to_the_claim() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let mut many = collection_file(2, &noise(1024));
    many[8..12].copy_from_slice(&u32::MAX.to_be_bytes());
    let mut eot = eot_file(&sfnt_file(&noise(1024)), 0);
    eot[4..8].copy_from_slice(&u32::MAX.to_le_bytes());
    for file in [&many, &eot] {
        let (result, peak) = peak_of(|| read_font(file, &FontLimits::default()));
        let _ = result;
        let (collection, peak2) = peak_of(|| read_collection(file, &FontLimits::default()));
        let _ = collection;
        assert!(peak < MIB && peak2 < MIB, "peaks {peak} {peak2}");
    }
}
