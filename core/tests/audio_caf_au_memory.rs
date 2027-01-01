#[path = "common/peak_alloc.rs"]
mod peak_alloc;

use peak_alloc::{peak_of, ReallocTrackingAllocator, LIVE};
use std::sync::atomic::Ordering;
use std::sync::Mutex;

use iqleb_core::{convert, ConvertOptions, OutputFormat};

#[global_allocator]
static ALLOCATOR: ReallocTrackingAllocator = ReallocTrackingAllocator;

static SERIAL: Mutex<()> = Mutex::new(());

const MIB: usize = 1 << 20;
const N: usize = 2 * 65_536 + 123;

fn pcm(channels: usize, frames: usize) -> Vec<u8> {
    (0..frames * channels)
        .flat_map(|index| (((index * 37) % 4001) as i16 - 2000).to_le_bytes())
        .collect()
}

fn wav(channels: u16, frames: usize) -> Vec<u8> {
    let data = pcm(usize::from(channels), frames);
    let mut out = b"RIFF".to_vec();
    out.extend((36 + data.len() as u32).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16_u32.to_le_bytes());
    out.extend(1_u16.to_le_bytes());
    out.extend(channels.to_le_bytes());
    out.extend(44_100_u32.to_le_bytes());
    out.extend((44_100 * u32::from(channels) * 2).to_le_bytes());
    out.extend((channels * 2).to_le_bytes());
    out.extend(16_u16.to_le_bytes());
    out.extend(b"data");
    out.extend((data.len() as u32).to_le_bytes());
    out.extend(data);
    out
}

fn au(frames: usize) -> Vec<u8> {
    let mut out = b".snd".to_vec();
    out.extend(24_u32.to_be_bytes());
    out.extend((frames as u32 * 4).to_be_bytes());
    out.extend(3_u32.to_be_bytes());
    out.extend(44_100_u32.to_be_bytes());
    out.extend(2_u32.to_be_bytes());
    out.extend(pcm(2, frames).chunks(2).flat_map(|pair| [pair[1], pair[0]]));
    out
}

fn caf_chunk(kind: &[u8; 4], size: i64, body: &[u8]) -> Vec<u8> {
    let mut out = kind.to_vec();
    out.extend(size.to_be_bytes());
    out.extend(body);
    out
}

fn caf_desc(
    kind: &[u8; 4],
    flags: u32,
    bytes: u32,
    frames: u32,
    channels: u32,
    bits: u32,
) -> Vec<u8> {
    let mut body = 44_100.0_f64.to_be_bytes().to_vec();
    body.extend(kind);
    for value in [flags, bytes, frames, channels, bits] {
        body.extend(value.to_be_bytes());
    }
    caf_chunk(b"desc", 32, &body)
}

fn caf_data(size: i64, payload: &[u8]) -> Vec<u8> {
    let mut body = 0_u32.to_be_bytes().to_vec();
    body.extend(payload);
    caf_chunk(b"data", size, &body)
}

fn caf_file(chunks: &[Vec<u8>]) -> Vec<u8> {
    let mut out = b"caff\0\x01\0\0".to_vec();
    chunks.iter().for_each(|chunk| out.extend(chunk));
    out
}

fn caf(frames: usize) -> Vec<u8> {
    let payload = pcm(2, frames);
    caf_file(&[
        caf_desc(b"lpcm", 2, 4, 1, 2, 16),
        caf_data(4 + payload.len() as i64, &payload),
    ])
}

fn convert_bytes(bytes: &[u8], extension: &str, to: OutputFormat) -> Vec<u8> {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join(format!("in.{extension}"));
    std::fs::write(&input, bytes).unwrap();
    let output = dir.path().join("out.bin");
    let options = ConvertOptions {
        to,
        ..ConvertOptions::default()
    };
    convert(&input, &output, &options, |_| {}).unwrap();
    std::fs::read(output).unwrap()
}

fn flac_caf(frames: usize) -> Vec<u8> {
    let flac = convert_bytes(&wav(2, frames), "wav", OutputFormat::Flac);
    let mut at = 4;
    loop {
        let header = flac[at];
        let size = usize::from(flac[at + 1]) << 16
            | usize::from(flac[at + 2]) << 8
            | usize::from(flac[at + 3]);
        at += 4 + size;
        if header & 0x80 != 0 {
            break;
        }
    }
    let mut cookie = b"fLaC".to_vec();
    cookie.push(0x80);
    cookie.extend([0, 0, 34]);
    cookie.extend(&flac[8..42]);
    let audio = &flac[at..];
    let mut pakt = 0_i64.to_be_bytes().to_vec();
    pakt.extend((frames as i64).to_be_bytes());
    pakt.extend([0; 8]);
    caf_file(&[
        caf_desc(b"flac", 0, 0, 4096, 2, 16),
        caf_chunk(b"kuki", cookie.len() as i64, &cookie),
        caf_chunk(b"pakt", pakt.len() as i64, &pakt),
        caf_data(4 + audio.len() as i64, audio),
    ])
}

fn mp3_packets(count: usize) -> Vec<Vec<u8>> {
    let bytes = std::fs::read(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mp3/cbr_stereo.mp3"),
    )
    .unwrap();
    let mut at = 0;
    let mut frames = Vec::new();
    while at + 4 <= bytes.len() && bytes[at] == 0xFF {
        let length = 144_000 * 128 / 44_100 + usize::from(bytes[at + 2] >> 1 & 1);
        frames.push(bytes[at..at + length].to_vec());
        at += length;
    }
    frames.remove(0);
    frames.into_iter().cycle().take(count).collect()
}

fn mp3_caf(frames: usize) -> Vec<u8> {
    let packets = mp3_packets(frames.div_ceil(1152));
    let mut pakt = (packets.len() as i64).to_be_bytes().to_vec();
    pakt.extend((frames as i64).to_be_bytes());
    pakt.extend([0; 4]);
    pakt.extend(((packets.len() * 1152 - frames) as i32).to_be_bytes());
    for packet in &packets {
        pakt.extend([
            0x80 | (packet.len() >> 7) as u8,
            (packet.len() & 0x7F) as u8,
        ]);
    }
    let payload = packets.concat();
    caf_file(&[
        caf_desc(b".mp3", 0, 0, 1152, 2, 0),
        caf_chunk(b"pakt", pakt.len() as i64, &pakt),
        caf_data(4 + payload.len() as i64, &payload),
    ])
}

fn m4a(frames: usize) -> Vec<u8> {
    convert_bytes(&wav(2, frames), "wav", OutputFormat::M4a)
}

fn peak_converting(bytes: &[u8], extension: &str, to: OutputFormat) -> usize {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join(format!("in.{extension}"));
    std::fs::write(&input, bytes).unwrap();
    let output = dir.path().join("out.bin");
    let options = ConvertOptions {
        to,
        ..ConvertOptions::default()
    };
    peak_of(|| convert(&input, &output, &options, |_| {})).1
}

fn peak_refusing(bytes: &[u8], extension: &str) -> usize {
    peak_converting(bytes, extension, OutputFormat::Wav)
}

fn reader_inputs(frames: usize) -> [(&'static str, &'static str, Vec<u8>); 5] {
    [
        ("au", "au", au(frames)),
        ("caf pcm", "caf", caf(frames)),
        ("caf flac", "caf", flac_caf(frames)),
        ("caf mp3", "caf", mp3_caf(frames)),
        ("m4a alac", "m4a", m4a(frames)),
    ]
}

#[test]
fn the_allocation_peak_does_not_grow_from_n_to_8n_frames() {
    let _serial = SERIAL.lock().unwrap();
    let small = reader_inputs(N);
    let large = reader_inputs(8 * N);
    for ((name, extension, small), (_, _, large)) in small.iter().zip(&large) {
        for to in [
            OutputFormat::Wav,
            OutputFormat::Aiff,
            OutputFormat::Flac,
            OutputFormat::Caf,
            OutputFormat::Au,
        ] {
            let at_n = peak_converting(small, extension, to);
            let at_8n = peak_converting(large, extension, to);
            println!("{name} to {to:?}: {at_n} at N, {at_8n} at 8N");
            assert!(
                at_8n <= at_n + MIB,
                "{name} to {to:?}: {at_8n} bytes at 8N against {at_n} at N"
            );
        }
    }
}

#[test]
fn every_reader_stays_under_a_fixed_ceiling_at_8n_frames() {
    let _serial = SERIAL.lock().unwrap();
    for (name, extension, large) in reader_inputs(8 * N) {
        let peak = peak_converting(&large, extension, OutputFormat::Wav);
        println!("{name}: {peak}");
        assert!(peak < 24 * MIB, "{name}: {peak}");
    }
}

#[test]
fn sizes_that_lie_cost_no_allocation_before_the_refusal() {
    let _serial = SERIAL.lock().unwrap();
    let mut lying_au = au(8);
    lying_au[8..12].copy_from_slice(&u32::MAX.to_be_bytes());
    lying_au[16..20].copy_from_slice(&u32::MAX.to_be_bytes());
    let huge = |kind: &[u8; 4], size: i64| {
        caf_file(&[
            caf_desc(b"lpcm", 2, 4, 1, 2, 16),
            caf_chunk(kind, size, &[0; 8]),
            caf_data(4 + 32, &[0; 32]),
        ])
    };
    let cases = [
        ("au", lying_au),
        ("caf", huge(b"kuki", i64::MAX)),
        ("caf", huge(b"pakt", 1 << 40)),
        ("caf", huge(b"info", 1 << 33)),
        ("caf", huge(b"free", i64::MIN)),
    ];
    for (extension, file) in cases {
        let peak = peak_refusing(&file, extension);
        assert!(peak < MIB, "{extension}: {peak}");
    }
}

#[test]
fn a_chunk_walk_of_65536_chunks_stays_under_a_megabyte() {
    let _serial = SERIAL.lock().unwrap();
    let mut chunks = vec![caf_desc(b"lpcm", 2, 4, 1, 2, 16)];
    chunks.extend((0..65_534).map(|_| caf_chunk(b"free", 0, &[])));
    chunks.push(caf_data(4 + 32, &[0; 32]));
    let peak = peak_refusing(&caf_file(&chunks), "caf");
    println!("chunk walk: {peak}");
    assert!(peak < MIB, "{peak}");
}

#[test]
fn chunks_at_the_eight_mebibyte_cap_stay_under_a_fixed_ceiling() {
    let _serial = SERIAL.lock().unwrap();
    let desc = caf_desc(b"alac", 1, 0, 16, 2, 0);
    let mut cookie = 16_u32.to_be_bytes().to_vec();
    cookie.extend([0, 16, 40, 10, 14, 2, 0, 255, 0, 0, 0, 0, 0, 0, 0, 0]);
    cookie.extend(44_100_u32.to_be_bytes());
    cookie.resize(8 * MIB, 0);
    let mut pakt = 8_000_000_i64.to_be_bytes().to_vec();
    pakt.extend([0; 16]);
    pakt.resize(24 + 8_000_000, 1);
    let file = caf_file(&[
        desc,
        caf_chunk(b"kuki", cookie.len() as i64, &cookie),
        caf_chunk(b"pakt", pakt.len() as i64, &pakt),
        caf_data(4 + 64, &[0; 64]),
    ]);
    let peak = peak_refusing(&file, "caf");
    println!("kuki and pakt at the cap: {peak}");
    assert!(peak < 64 * MIB, "{peak}");
}

#[test]
fn an_au_annotation_field_past_the_cap_stays_under_a_fixed_ceiling() {
    let _serial = SERIAL.lock().unwrap();
    let mut file = au(8);
    let notes = vec![b'a'; 9 * MIB];
    file[4..8].copy_from_slice(&(24 + notes.len() as u32).to_be_bytes());
    file.splice(24..24, notes);
    let peak = peak_refusing(&file, "au");
    println!("annotation past the cap: {peak}");
    assert!(peak < 40 * MIB, "{peak}");
}

#[test]
fn a_wide_alac_cookie_with_the_longest_frames_stays_under_a_fixed_ceiling() {
    let _serial = SERIAL.lock().unwrap();
    let desc = caf_desc(b"alac", 1, 0, 65_536, 8, 0);
    let mut cookie = 65_536_u32.to_be_bytes().to_vec();
    cookie.extend([0, 32, 40, 10, 14, 8, 0, 255, 0, 0, 0, 0, 0, 0, 0, 0]);
    cookie.extend(44_100_u32.to_be_bytes());
    let mut pakt = 1_i64.to_be_bytes().to_vec();
    pakt.extend(65_536_i64.to_be_bytes());
    pakt.extend([0; 8]);
    pakt.extend([0x87, 0x80, 0x00]);
    let file = caf_file(&[
        desc,
        caf_chunk(b"kuki", cookie.len() as i64, &cookie),
        caf_chunk(b"pakt", pakt.len() as i64, &pakt),
        caf_data(4 + 0x1C000, &vec![0x55; 0x1C000]),
    ]);
    let peak = peak_refusing(&file, "caf");
    println!("wide alac: {peak}");
    assert!(peak < 48 * MIB, "{peak}");
}

#[test]
fn a_file_that_converts_leaves_no_allocation_behind() {
    let _serial = SERIAL.lock().unwrap();
    let file = au(4_000);
    let before = LIVE.load(Ordering::Relaxed);
    let _ = convert_bytes(&file, "au", OutputFormat::Caf);
    let after = LIVE.load(Ordering::Relaxed);
    assert!(
        after <= before + 64 * 1024,
        "{before} before, {after} after"
    );
}
