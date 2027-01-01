use std::io::{Cursor, Read, Seek, SeekFrom, Write};

use iqleb_core::audio::{
    encoder, AudioOptions, AudioTags, ChannelLayout, CoverArt, NumberOf, PcmChunk, PcmEncoder,
    PcmSpec, SampleFormat, FRAME_FRAMES,
};
use iqleb_core::OutputFormat;

fn spec(rate: u32, layout: ChannelLayout, format: SampleFormat) -> PcmSpec {
    PcmSpec {
        sample_rate: rate,
        layout,
        format,
    }
}

fn full_tags() -> AudioTags {
    AudioTags {
        title: Some("Title".into()),
        artist: Some("Artist".into()),
        album: Some("Album".into()),
        album_artist: Some("Band".into()),
        genre: Some("Jazz".into()),
        comment: Some("Note".into()),
        year: Some(1999),
        track: Some(NumberOf {
            number: 3,
            total: Some(12),
        }),
        disc: Some(NumberOf {
            number: 70_000,
            total: None,
        }),
        cover: Some(CoverArt {
            mime: "image/jpeg".into(),
            data: vec![0xFF, 0xD8, 0xFF, 0xD9],
        }),
    }
}

fn silence(spec: PcmSpec, frames: usize) -> Vec<u8> {
    vec![0; frames * spec.channels() * spec.format.bytes()]
}

fn encode_to<S: Read + Write + Seek>(
    mut sink: S,
    spec: PcmSpec,
    tags: &AudioTags,
    frames: usize,
) -> S {
    let mut encoder = encoder(OutputFormat::M4a, &AudioOptions::default()).unwrap();
    encoder.begin(&mut sink, &spec, None, tags).unwrap();
    if frames > 0 {
        encoder
            .write(
                &mut sink,
                &PcmChunk::new(spec, silence(spec, frames)).unwrap(),
            )
            .unwrap();
    }
    encoder.finish(&mut sink).unwrap();
    sink
}

fn encode_bytes(spec: PcmSpec, tags: &AudioTags, frames: usize) -> Vec<u8> {
    encode_to(Cursor::new(Vec::new()), spec, tags, frames).into_inner()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn unhex(text: &str) -> Vec<u8> {
    let digits: Vec<u8> = text.bytes().filter(u8::is_ascii_hexdigit).collect();
    digits
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
        .collect()
}

struct Offset {
    base: u64,
    bytes: Vec<u8>,
    at: u64,
}

impl Offset {
    fn new(base: u64) -> Self {
        Self {
            base,
            bytes: Vec::new(),
            at: base,
        }
    }

    fn into_bytes(self) -> Vec<u8> {
        self.bytes
    }
}

impl Read for Offset {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let from = (self.at - self.base) as usize;
        let count = buf.len().min(self.bytes.len().saturating_sub(from));
        buf[..count].copy_from_slice(&self.bytes[from..from + count]);
        self.at += count as u64;
        Ok(count)
    }
}

impl Write for Offset {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let from = (self.at - self.base) as usize;
        if self.bytes.len() < from + buf.len() {
            self.bytes.resize(from + buf.len(), 0);
        }
        self.bytes[from..from + buf.len()].copy_from_slice(buf);
        self.at += buf.len() as u64;
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Seek for Offset {
    fn seek(&mut self, to: SeekFrom) -> std::io::Result<u64> {
        self.at = match to {
            SeekFrom::Start(at) => at,
            SeekFrom::End(delta) => {
                (self.base + self.bytes.len() as u64).wrapping_add_signed(delta)
            }
            SeekFrom::Current(delta) => self.at.wrapping_add_signed(delta),
        };
        Ok(self.at)
    }
}

const PLAIN: &str = concat!(
    "00000020667479704d344120000000004d3441206d70343269736f6d000000000000024d6d6f6f76000000786d766864",
    "01000000000000000000000000000000000000000000ac44000000000000006400010000010000000000000000000000",
    "000100000000000000000000000000000001000000000000000000000000000040000000000000000000000000000000",
    "00000000000000000000000000000002000001cd7472616b00000068746b686401000003000000000000000000000000",
    "000000000000000100000000000000000000006400000000000000000000000001000000000100000000000000000000",
    "00000000000100000000000000000000000000004000000000000000000000000000015d6d6469610000002c6d646864",
    "01000000000000000000000000000000000000000000ac44000000000000006455c400000000002d68646c7200000000",
    "00000000736f756e000000000000000000000000536f756e6448616e646c657200000000fc6d696e6600000010736d68",
    "6400000000000000000000002464696e660000001c6472656600000000000000010000000c75726c2000000001000000",
    "c07374626c0000005873747364000000000000000100000048616c616300000000000000010000000000000000000200",
    "1000000000ac44000000000024616c616300000000000010000010280a0e0200ff000000210001c6c80000ac44000000",
    "1873747473000000000000000100000001000000640000001c7374736300000000000000010000000100000001000000",
    "01000000187374737a00000000000000000000000100000021000000147374636f00000000000000010000027d000000",
    "016d6461740000000000000031200010000000c8040013080981f8c1ff80000013080981f8c1ff800000fd4fd5c0",
);

const TAGGED: &str = concat!(
    "00000020667479704d344120000000004d3441206d70343269736f6d00000000000003be6d6f6f76000000786d766864",
    "01000000000000000000000000000000000000000000bb80000000000000200a00010000010000000000000000000000",
    "000100000000000000000000000000000001000000000000000000000000000040000000000000000000000000000000",
    "00000000000000000000000000000002000001dd7472616b00000068746b686401000003000000000000000000000000",
    "000000000000000100000000000000000000200a00000000000000000000000001000000000100000000000000000000",
    "00000000000100000000000000000000000000004000000000000000000000000000016d6d6469610000002c6d646864",
    "01000000000000000000000000000000000000000000bb80000000000000200a55c400000000002d68646c7200000000",
    "00000000736f756e000000000000000000000000536f756e6448616e646c6572000000010c6d696e6600000010736d68",
    "6400000000000000000000002464696e660000001c6472656600000000000000010000000c75726c2000000001000000",
    "d07374626c0000005873747364000000000000000100000048616c616300000000000000010000000000000000000100",
    "1000000000bb80000000000024616c616300000000000010000010280a0e0100ff0000001400000a9b0000bb80000000",
    "207374747300000000000000020000000200001000000000010000000a0000001c737473630000000000000001000000",
    "010000000300000001000000207374737a00000000000000000000000300000013000000130000001400000014737463",
    "6f0000000000000001000003ee0000016175647461000001596d657461000000000000002168646c7200000000000000",
    "006d6469726170706c0000000000000000000000012c696c73740000001da96e616d0000001564617461000000010000",
    "00005469746c650000001ea9415254000000166461746100000001000000004172746973740000001da9616c62000000",
    "15646174610000000100000000416c62756d0000001c614152540000001464617461000000010000000042616e640000",
    "001ca967656e000000146461746100000001000000004a617a7a0000001ca9636d740000001464617461000000010000",
    "00004e6f74650000001ca964617900000014646174610000000100000000313939390000002074726b6e000000186461",
    "7461000000000000000000000003000c0000000000206469736b000000186461746100000000000000000000ffff0000",
    "00000000001c636f767200000014646174610000000d00000000ffd8ffd9000000016d646174000000000000004a0000",
    "00000013080981f8c1ff800000ff87fff0000000000013080981f8c1ff800000ff87fff0000010000000140000130809",
    "81f8c1ff80000057",
);

const EMPTY: &str = concat!(
    "00000020667479704d344120000000004d3441206d70343269736f6d00000000000002316d6f6f76000000786d766864",
    "01000000000000000000000000000000000000000000ac44000000000000000000010000010000000000000000000000",
    "000100000000000000000000000000000001000000000000000000000000000040000000000000000000000000000000",
    "00000000000000000000000000000002000001b17472616b00000068746b686401000003000000000000000000000000",
    "000000000000000100000000000000000000000000000000000000000000000001000000000100000000000000000000",
    "0000000000010000000000000000000000000000400000000000000000000000000001416d6469610000002c6d646864",
    "01000000000000000000000000000000000000000000ac44000000000000000055c400000000002d68646c7200000000",
    "00000000736f756e000000000000000000000000536f756e6448616e646c657200000000e06d696e6600000010736d68",
    "6400000000000000000000002464696e660000001c6472656600000000000000010000000c75726c2000000001000000",
    "a47374626c0000005873747364000000000000000100000048616c616300000000000000010000000000000000000200",
    "1000000000ac44000000000024616c616300000000000010000010280a0e0200ff00000000000000000000ac44000000",
    "1073747473000000000000000000000010737473630000000000000000000000147374737a0000000000000000000000",
    "00000000107374636f0000000000000000000000016d6461740000000000000010",
);

const EXACT: &str = concat!(
    "00000020667479704d344120000000004d3441206d70343269736f6d000000000000024d6d6f6f76000000786d766864",
    "010000000000000000000000000000000000000000017700000000000000100000010000010000000000000000000000",
    "000100000000000000000000000000000001000000000000000000000000000040000000000000000000000000000000",
    "00000000000000000000000000000002000001cd7472616b00000068746b686401000003000000000000000000000000",
    "000000000000000100000000000000000000100000000000000000000000000001000000000100000000000000000000",
    "00000000000100000000000000000000000000004000000000000000000000000000015d6d6469610000002c6d646864",
    "010000000000000000000000000000000000000000017700000000000000100055c400000000002d68646c7200000000",
    "00000000736f756e000000000000000000000000536f756e6448616e646c657200000000fc6d696e6600000010736d68",
    "6400000000000000000000002464696e660000001c6472656600000000000000010000000c75726c2000000001000000",
    "c07374626c0000005873747364000000000000000100000048616c616300000000000000010000000000000000000200",
    "10000000000000000000000024616c616300000000000010000010280a0e0200ff000000200000177000017700000000",
    "1873747473000000000000000100000001000010000000001c7374736300000000000000010000000100000001000000",
    "01000000187374737a00000000000000000000000100000020000000147374636f00000000000000010000027d000000",
    "016d6461740000000000000030200000040013080981f8c1ff80000013080981f8c1ff800000ff87ffbfe1fffc",
);

const SURROUND: &str = concat!(
    "00000020667479704d344120000000004d3441206d70343269736f6d00000000000002656d6f6f76000000786d766864",
    "01000000000000000000000000000000000000000000ac44000000000000003200010000010000000000000000000000",
    "000100000000000000000000000000000001000000000000000000000000000040000000000000000000000000000000",
    "00000000000000000000000000000002000001e57472616b00000068746b686401000003000000000000000000000000",
    "000000000000000100000000000000000000003200000000000000000000000001000000000100000000000000000000",
    "0000000000010000000000000000000000000000400000000000000000000000000001756d6469610000002c6d646864",
    "01000000000000000000000000000000000000000000ac44000000000000003255c400000000002d68646c7200000000",
    "00000000736f756e000000000000000000000000536f756e6448616e646c657200000001146d696e6600000010736d68",
    "6400000000000000000000002464696e660000001c6472656600000000000000010000000c75726c2000000001000000",
    "d87374626c0000007073747364000000000000000100000060616c616300000000000000010000000000000000000600",
    "1800000000ac44000000000024616c616300000000000010000018280a0e0600ff00000193002b63b00000ac44000000",
    "186368616e00000000007c00060000000000000000000000187374747300000000000000010000000100000032000000",
    "1c737473630000000000000001000000010000000100000001000000187374737a000000000000000000000001000001",
    "93000000147374636f000000000000000100000295000000016d64617400000000000001a30000140000006400001308",
    "0981f8c1ff80000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
    "00000000000000000000e520001400000064040013080981f8c1ff80000013080981f8c1ff8000000000000000000000",
    "000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
    "0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000e5729100",
    "0a000000320200098404c0fc60ffc00000098404c0fc60ffc00000000000000000000000000000000000000000000000",
    "000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
    "0000000000000000000000000000000000000000000000000000000000000072b940800500000019000004c202607e30",
    "7fe000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
    "0000000000003978",
);

fn golden(case: &str, expected: &str, spec: PcmSpec, tags: &AudioTags, frames: usize) {
    let bytes = encode_bytes(spec, tags, frames);
    assert_eq!(hex(&bytes), hex(&unhex(expected)), "{case}");
}

#[test]
fn the_muxer_writes_the_pinned_layout_for_a_short_stereo_file() {
    golden(
        "plain",
        PLAIN,
        spec(44_100, ChannelLayout::STEREO, SampleFormat::S16),
        &AudioTags::default(),
        100,
    );
}

#[test]
fn the_muxer_writes_the_pinned_layout_with_every_tag_and_a_short_last_packet() {
    golden(
        "tagged",
        TAGGED,
        spec(48_000, ChannelLayout::MONO, SampleFormat::S16),
        &full_tags(),
        8_202,
    );
}

#[test]
fn the_muxer_writes_the_pinned_layout_for_a_file_without_audio() {
    golden(
        "empty",
        EMPTY,
        spec(44_100, ChannelLayout::STEREO, SampleFormat::S16),
        &AudioTags::default(),
        0,
    );
}

#[test]
fn the_muxer_writes_the_pinned_layout_for_one_full_packet_at_a_rate_above_16_bits() {
    golden(
        "exact",
        EXACT,
        spec(96_000, ChannelLayout::STEREO, SampleFormat::S16),
        &AudioTags::default(),
        4_096,
    );
}

#[test]
fn the_muxer_writes_the_pinned_layout_for_six_channels_at_24_bits() {
    golden(
        "surround",
        SURROUND,
        spec(44_100, ChannelLayout::new(6).unwrap(), SampleFormat::S24),
        &AudioTags::default(),
        50,
    );
}

fn position_of(bytes: &[u8], kind: &[u8; 4]) -> Option<usize> {
    bytes.windows(4).position(|window| window == kind)
}

fn encoded_at(base: u64) -> Vec<u8> {
    encode_to(
        Offset::new(base),
        spec(44_100, ChannelLayout::STEREO, SampleFormat::S16),
        &AudioTags::default(),
        100,
    )
    .into_bytes()
}

#[test]
fn a_file_that_ends_exactly_at_4_gib_keeps_32_bit_chunk_offsets() {
    let base = u64::from(u32::MAX) - PLAIN.len() as u64 / 2;
    let bytes = encoded_at(base);
    assert!(position_of(&bytes, b"co64").is_none());
    let stco = position_of(&bytes, b"stco").unwrap();
    let offset = u32::from_be_bytes(bytes[stco + 12..stco + 16].try_into().unwrap());
    let moov = u32::from_be_bytes(bytes[32..36].try_into().unwrap()) as u64;
    assert_eq!(u64::from(offset), base + 32 + moov + 16);
    assert_eq!(bytes.len() as u64 + base, u64::from(u32::MAX));
}

#[test]
fn a_file_that_passes_4_gib_switches_to_64_bit_chunk_offsets() {
    let base = u64::from(u32::MAX) - PLAIN.len() as u64 / 2 + 1;
    let bytes = encoded_at(base);
    assert!(position_of(&bytes, b"stco").is_none());
    let co64 = position_of(&bytes, b"co64").unwrap();
    assert_eq!(&bytes[co64 + 4..co64 + 12], &[0, 0, 0, 0, 0, 0, 0, 1]);
    let offset = u64::from_be_bytes(bytes[co64 + 12..co64 + 20].try_into().unwrap());
    let moov = u32::from_be_bytes(bytes[32..36].try_into().unwrap()) as u64;
    assert_eq!(offset, base + 32 + moov + 16);
    let mdat = position_of(&bytes, b"mdat").unwrap();
    assert_eq!(offset - base, mdat as u64 + 12);
    assert_eq!(&bytes[mdat - 4..mdat], &[0, 0, 0, 1]);
}

fn rate_field(rate: u32) -> [u8; 4] {
    let bytes = encode_bytes(
        spec(rate, ChannelLayout::STEREO, SampleFormat::S16),
        &AudioTags::default(),
        100,
    );
    let at = position_of(&bytes, b"alac").unwrap() + 28;
    bytes[at..at + 4].try_into().unwrap()
}

#[test]
fn the_sample_entry_rate_is_16_16_fixed_point_up_to_65535_hz_and_zero_above() {
    assert_eq!(rate_field(44_100), [0xAC, 0x44, 0, 0]);
    assert_eq!(rate_field(65_535), [0xFF, 0xFF, 0, 0]);
    assert_eq!(rate_field(65_536), [0, 0, 0, 0]);
}

fn written_after(frames: usize) -> usize {
    let spec = spec(44_100, ChannelLayout::STEREO, SampleFormat::S16);
    let mut encoder = encoder(OutputFormat::M4a, &AudioOptions::default()).unwrap();
    let mut sink = Cursor::new(Vec::new());
    encoder
        .begin(&mut sink, &spec, None, &AudioTags::default())
        .unwrap();
    encoder
        .write(
            &mut sink,
            &PcmChunk::new(spec, silence(spec, frames)).unwrap(),
        )
        .unwrap();
    sink.into_inner().len()
}

#[test]
fn a_full_packet_reaches_the_sink_as_soon_as_its_last_frame_arrives() {
    let header = written_after(0);
    assert_eq!(header, 48);
    assert_eq!(written_after(FRAME_FRAMES - 1), header);
    assert!(written_after(FRAME_FRAMES) > header);
}

#[test]
fn the_working_set_adds_the_run_buffers_to_the_copy_block() {
    let spec = spec(44_100, ChannelLayout::STEREO, SampleFormat::S16);
    let mut encoder = encoder(OutputFormat::M4a, &AudioOptions::default()).unwrap();
    assert_eq!(encoder.working_set_bytes(), 1 << 20);
    encoder
        .begin(
            &mut Cursor::new(Vec::new()),
            &spec,
            None,
            &AudioTags::default(),
        )
        .unwrap();
    assert!(encoder.working_set_bytes() >= (1 << 20) + (FRAME_FRAMES << 5));
}

struct FlushFirst {
    inner: Cursor<Vec<u8>>,
    unflushed: bool,
    reads: usize,
}

impl Read for FlushFirst {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        assert!(self.reads > 0 || !self.unflushed, "read before flush");
        self.reads += 1;
        self.inner.read(buf)
    }
}

impl Write for FlushFirst {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.unflushed = true;
        self.inner.write(buf)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.unflushed = false;
        Ok(())
    }
}

impl Seek for FlushFirst {
    fn seek(&mut self, to: SeekFrom) -> std::io::Result<u64> {
        self.inner.seek(to)
    }
}

#[test]
fn the_sink_is_flushed_before_the_packets_are_read_back_to_make_room_for_moov() {
    let sink = FlushFirst {
        inner: Cursor::new(Vec::new()),
        unflushed: false,
        reads: 0,
    };
    let sink = encode_to(
        sink,
        spec(44_100, ChannelLayout::STEREO, SampleFormat::S16),
        &AudioTags::default(),
        100,
    );
    assert_eq!(hex(&sink.inner.into_inner()), hex(&unhex(PLAIN)));
}

#[test]
fn a_finished_file_leaves_the_sink_positioned_at_its_end() {
    let mut sink = encode_to(
        Cursor::new(Vec::new()),
        spec(44_100, ChannelLayout::STEREO, SampleFormat::S16),
        &AudioTags::default(),
        100,
    );
    let end = sink.get_ref().len() as u64;
    assert_eq!(sink.stream_position().unwrap(), end);
}

#[test]
fn whole_packets_share_one_time_to_sample_entry() {
    let bytes = encode_bytes(
        spec(44_100, ChannelLayout::STEREO, SampleFormat::S16),
        &AudioTags::default(),
        FRAME_FRAMES * 2,
    );
    let at = position_of(&bytes, b"stts").unwrap();
    let words: Vec<u32> = bytes[at + 8..at + 24]
        .as_chunks::<4>()
        .0
        .iter()
        .map(|word| u32::from_be_bytes(*word))
        .collect();
    assert_eq!(&words[..3], &[1, 2, FRAME_FRAMES as u32]);
    assert_eq!(&bytes[at + 24..at + 28], b"stsc");
}

struct Truncated(Cursor<Vec<u8>>);

impl Read for Truncated {
    fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
        Ok(0)
    }
}

impl Write for Truncated {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.write(buf)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Seek for Truncated {
    fn seek(&mut self, to: SeekFrom) -> std::io::Result<u64> {
        self.0.seek(to)
    }
}

#[test]
fn a_sink_that_cannot_read_back_its_packets_fails_instead_of_looping() {
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let spec = spec(44_100, ChannelLayout::STEREO, SampleFormat::S16);
        let mut sink = Truncated(Cursor::new(Vec::new()));
        let mut encoder = encoder(OutputFormat::M4a, &AudioOptions::default()).unwrap();
        encoder
            .begin(&mut sink, &spec, None, &AudioTags::default())
            .unwrap();
        encoder
            .write(&mut sink, &PcmChunk::new(spec, silence(spec, 100)).unwrap())
            .unwrap();
        let _ = sender.send(encoder.finish(&mut sink).is_err());
    });
    let failed = receiver.recv_timeout(std::time::Duration::from_secs(20));
    assert_eq!(failed, Ok(true));
}
