use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use iqleb_core::audio::{
    AudioTags, ChannelLayout, PcmChunk, PcmEncoder, PcmSpec, SampleFormat, WavEncoder,
};
use iqleb_core::OutputFormat;

use super::support::{
    fmt_body, options, parse_wav, position_of, raw_chunk, run, run_with, signal, wav, wav_from_fmt,
    wav_with, Depth,
};

pub fn extensible(rate: u32, channels: u16, bits: u16, mask: u32, tag: u16) -> Vec<u8> {
    let bytes = bits.div_ceil(8);
    let mut body = Vec::new();
    body.extend(0xFFFE_u16.to_le_bytes());
    body.extend(channels.to_le_bytes());
    body.extend(rate.to_le_bytes());
    body.extend((rate * u32::from(channels * bytes)).to_le_bytes());
    body.extend((channels * bytes).to_le_bytes());
    body.extend((bytes * 8).to_le_bytes());
    body.extend(22_u16.to_le_bytes());
    body.extend(bits.to_le_bytes());
    body.extend(mask.to_le_bytes());
    body.extend(tag.to_le_bytes());
    body.extend([0, 0, 0, 0, 0x10, 0, 0x80, 0, 0, 0xAA, 0, 0x38, 0x9B, 0x71]);
    body
}

pub fn masked_wav(dir: &Path, channels: u16, depth: Depth, mask: u32, data: &[u8]) -> PathBuf {
    let input = dir.join("in.wav");
    let bits = depth.bytes() as u16 * 8;
    let fmt = extensible(48_000, channels, bits, mask, 1);
    std::fs::write(&input, wav_from_fmt(&fmt, &[], data)).unwrap();
    input
}

pub fn mask_and_data(path: &Path) -> (u32, Vec<u8>) {
    let bytes = std::fs::read(path).unwrap();
    let at = position_of(&bytes, b"fmt ") + 8;
    let mask = u32::from_le_bytes(bytes[at + 20..at + 24].try_into().unwrap());
    (mask, parse_wav(&bytes).data)
}

#[test]
fn extensible_files_with_channel_masks_convert_bit_exact() {
    let dir = tempfile::tempdir().unwrap();
    let data = signal(Depth::S24, 6, 3_000);
    let input = dir.path().join("a.wav");
    std::fs::write(
        &input,
        wav_from_fmt(&extensible(48_000, 6, 24, 0x3F, 1), &[], &data),
    )
    .unwrap();
    let (aiff, back) = (dir.path().join("b.aiff"), dir.path().join("c.wav"));
    run(&input, &aiff, OutputFormat::Aiff).unwrap();
    run(&aiff, &back, OutputFormat::Wav).unwrap();
    let parts = parse_wav(&std::fs::read(&back).unwrap());
    assert_eq!(parts.data, data);
    assert_eq!(parts.tag, 0xFFFE);
}

#[test]
fn extensible_float_and_padded_container_bits_are_read() {
    let dir = tempfile::tempdir().unwrap();
    for (bits, tag, depth, data) in [
        (32, 3, Depth::F32, signal(Depth::F32, 2, 500)),
        (20, 1, Depth::S24, signal(Depth::S24, 2, 500)),
    ] {
        let input = dir.path().join("a.wav");
        std::fs::write(
            &input,
            wav_from_fmt(&extensible(44_100, 2, bits, 3, tag), &[], &data),
        )
        .unwrap();
        let (aiff, back) = (dir.path().join("a.aiff"), dir.path().join("b.wav"));
        run(&input, &aiff, OutputFormat::Aiff).unwrap();
        run(&aiff, &back, OutputFormat::Wav).unwrap();
        let parts = parse_wav(&std::fs::read(&back).unwrap());
        assert_eq!(parts.data, data, "{depth:?}");
    }
}

#[test]
fn rf64_files_with_a_ds64_chunk_are_read() {
    let dir = tempfile::tempdir().unwrap();
    let data = signal(Depth::S16, 2, 2_000);
    let mut ds64 = Vec::new();
    ds64.extend(0_u64.to_le_bytes());
    ds64.extend((data.len() as u64).to_le_bytes());
    ds64.extend(2_000_u64.to_le_bytes());
    ds64.extend(0_u32.to_le_bytes());
    let mut body = b"WAVE".to_vec();
    body.extend(raw_chunk(b"ds64", &ds64));
    body.extend(raw_chunk(b"fmt ", &fmt_body(44_100, 2, Depth::S16)));
    body.extend(b"data");
    body.extend(u32::MAX.to_le_bytes());
    body.extend(&data);
    let mut file = b"RF64".to_vec();
    file.extend(u32::MAX.to_le_bytes());
    file.extend(body);
    let input = dir.path().join("a.wav");
    std::fs::write(&input, file).unwrap();
    let back = dir.path().join("b.wav");
    let aiff = dir.path().join("b.aiff");
    run(&input, &aiff, OutputFormat::Aiff).unwrap();
    run(&aiff, &back, OutputFormat::Wav).unwrap();
    assert_eq!(parse_wav(&std::fs::read(&back).unwrap()).data, data);
}

#[test]
fn a_streamed_file_with_an_unsized_data_chunk_reads_to_the_end() {
    let dir = tempfile::tempdir().unwrap();
    let data = signal(Depth::S16, 1, 1_000);
    let mut file = wav(8_000, 1, Depth::S16, &data);
    let data_at = file
        .windows(4)
        .position(|window| window == b"data")
        .unwrap();
    file[data_at + 4..data_at + 8].copy_from_slice(&u32::MAX.to_le_bytes());
    let input = dir.path().join("a.wav");
    std::fs::write(&input, file).unwrap();
    let aiff = dir.path().join("a.aiff");
    let report = run(&input, &aiff, OutputFormat::Aiff).unwrap();
    assert_eq!(report.output_bytes % 2, 0);
}

#[test]
fn chunks_before_and_after_the_data_are_skipped_with_their_padding() {
    let dir = tempfile::tempdir().unwrap();
    let data = signal(Depth::S16, 2, 700);
    let mut file = wav_with(
        44_100,
        2,
        Depth::S16,
        &[raw_chunk(b"JUNK", &[1, 2, 3]), raw_chunk(b"fact", &[0; 4])],
        &data,
    );
    file.extend(raw_chunk(b"cue ", &[9; 5]));
    let riff = (file.len() - 8) as u32;
    file[4..8].copy_from_slice(&riff.to_le_bytes());
    let input = dir.path().join("a.wav");
    std::fs::write(&input, file).unwrap();
    let flac = dir.path().join("a.flac");
    let back = dir.path().join("b.wav");
    run(&input, &flac, OutputFormat::Flac).unwrap();
    run(&flac, &back, OutputFormat::Wav).unwrap();
    assert_eq!(parse_wav(&std::fs::read(&back).unwrap()).data, data);
}

#[test]
fn compressed_wav_is_refused_by_name() {
    let dir = tempfile::tempdir().unwrap();
    let mut adpcm = fmt_body(8_000, 1, Depth::S16);
    adpcm[..2].copy_from_slice(&2_u16.to_le_bytes());
    let input = dir.path().join("a.wav");
    std::fs::write(&input, wav_from_fmt(&adpcm, &[], &[0; 64])).unwrap();
    let output = dir.path().join("a.aiff");
    let error = run(&input, &output, OutputFormat::Aiff).unwrap_err();
    assert_eq!(error.kind(), "read-failed");
    assert!(error.to_string().contains("0x0002"), "{error}");
    assert!(!output.exists());
}

#[test]
fn a_file_that_is_not_riff_is_a_damaged_wav() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("a.wav");
    std::fs::write(&input, b"this is not a wave file at all, sorry").unwrap();
    let error = run(&input, &dir.path().join("a.flac"), OutputFormat::Flac).unwrap_err();
    assert_eq!(error.kind(), "read-failed");
}

#[test]
fn six_channel_output_uses_the_extensible_header_with_the_standard_mask() {
    let dir = tempfile::tempdir().unwrap();
    let data = signal(Depth::S16, 6, 400);
    let input = dir.path().join("a.wav");
    std::fs::write(&input, wav(48_000, 6, Depth::S16, &data)).unwrap();
    let aiff = dir.path().join("a.aiff");
    let out = dir.path().join("b.wav");
    run(&input, &aiff, OutputFormat::Aiff).unwrap();
    run(&aiff, &out, OutputFormat::Wav).unwrap();
    let bytes = std::fs::read(&out).unwrap();
    let fmt_at = bytes
        .windows(4)
        .position(|window| window == b"fmt ")
        .unwrap();
    assert_eq!(
        u32::from_le_bytes(bytes[fmt_at + 4..fmt_at + 8].try_into().unwrap()),
        40
    );
    assert_eq!(
        u32::from_le_bytes(bytes[fmt_at + 28..fmt_at + 32].try_into().unwrap()),
        0x3F
    );
    assert_eq!(&bytes[fmt_at + 32..fmt_at + 34], &1_u16.to_le_bytes());
}

struct HeaderSink {
    head: Vec<u8>,
    position: u64,
    length: u64,
}

impl Read for HeaderSink {
    fn read(&mut self, _buffer: &mut [u8]) -> std::io::Result<usize> {
        Ok(0)
    }
}

impl Write for HeaderSink {
    fn write(&mut self, buffer: &[u8]) -> std::io::Result<usize> {
        let start = self.position as usize;
        if start < self.head.len() {
            let take = buffer.len().min(self.head.len() - start);
            self.head[start..start + take].copy_from_slice(&buffer[..take]);
        }
        self.position += buffer.len() as u64;
        self.length = self.length.max(self.position);
        Ok(buffer.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Seek for HeaderSink {
    fn seek(&mut self, to: SeekFrom) -> std::io::Result<u64> {
        self.position = match to {
            SeekFrom::Start(at) => at,
            SeekFrom::End(delta) => (self.length as i64 + delta) as u64,
            SeekFrom::Current(delta) => (self.position as i64 + delta) as u64,
        };
        Ok(self.position)
    }
}

#[test]
fn output_past_four_gibibytes_is_written_as_rf64() {
    let spec = PcmSpec {
        sample_rate: 48_000,
        layout: ChannelLayout::MONO,
        format: SampleFormat::S16,
    };
    let mut sink = HeaderSink {
        head: vec![0; 128],
        position: 0,
        length: 0,
    };
    let mut encoder = WavEncoder::default();
    encoder
        .begin(&mut sink, &spec, None, &AudioTags::default())
        .unwrap();
    let chunk = PcmChunk::new(spec, vec![0; 65_536 * 2]).unwrap();
    let chunks = (1_u64 << 32) / chunk.bytes().len() as u64 + 1;
    for _ in 0..chunks {
        encoder.write(&mut sink, &chunk).unwrap();
    }
    encoder.finish(&mut sink).unwrap();

    let data_bytes = chunks * chunk.bytes().len() as u64;
    assert_eq!(&sink.head[..4], b"RF64");
    assert_eq!(
        u32::from_le_bytes(sink.head[4..8].try_into().unwrap()),
        u32::MAX
    );
    assert_eq!(&sink.head[12..16], b"ds64");
    assert_eq!(
        u64::from_le_bytes(sink.head[28..36].try_into().unwrap()),
        data_bytes
    );
    assert_eq!(
        u64::from_le_bytes(sink.head[36..44].try_into().unwrap()),
        data_bytes / 2
    );
    let data_at = sink
        .head
        .windows(4)
        .position(|window| window == b"data")
        .unwrap();
    assert_eq!(
        u32::from_le_bytes(sink.head[data_at + 4..data_at + 8].try_into().unwrap()),
        u32::MAX
    );
    assert_eq!(sink.length, data_at as u64 + 8 + data_bytes);
}

#[test]
fn small_output_stays_plain_riff_with_exact_sizes() {
    let dir = tempfile::tempdir().unwrap();
    let data = signal(Depth::U8, 1, 3);
    let aiff = dir.path().join("a.aiff");
    let input = dir.path().join("a.wav");
    std::fs::write(&input, wav(8_000, 1, Depth::U8, &data)).unwrap();
    run(&input, &aiff, OutputFormat::Aiff).unwrap();
    let out = dir.path().join("b.wav");
    run(&aiff, &out, OutputFormat::Wav).unwrap();
    let bytes = std::fs::read(&out).unwrap();
    assert_eq!(&bytes[..4], b"RIFF");
    assert_eq!(
        u32::from_le_bytes(bytes[4..8].try_into().unwrap()) as usize,
        bytes.len() - 8
    );
    assert_eq!(bytes.len() % 2, 0);
    assert_eq!(parse_wav(&bytes).data, data);
}

#[test]
fn four_channel_masks_survive_a_wav_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let data = signal(Depth::S16, 4, 500);
    for mask in [0x107_u32, 0x33] {
        let input = masked_wav(dir.path(), 4, Depth::S16, mask, &data);
        let back = dir.path().join("b.wav");
        let mut options = options(OutputFormat::Wav);
        options.audio.channels = Some(4);
        run_with(&input, &back, &options).unwrap();
        assert_eq!(mask_and_data(&back).0, mask);
    }
}
