use std::path::{Path, PathBuf};

pub use crate::audio_hostile::support::*;

pub const OUTPUT_ORDER: [&[usize]; 8] = [
    &[0],
    &[0, 1],
    &[2, 0, 1],
    &[2, 0, 1, 3],
    &[2, 0, 1, 3, 4],
    &[2, 0, 1, 4, 5, 3],
    &[2, 0, 1, 4, 5, 6, 3],
    &[2, 6, 7, 0, 1, 4, 5, 3],
];

const ELEMENTS: [&[u32]; 8] = [
    &[0],
    &[1],
    &[0, 1],
    &[0, 1, 0],
    &[0, 1, 1],
    &[0, 1, 1, 3],
    &[0, 1, 1, 0, 3],
    &[0, 1, 1, 1, 3],
];

pub fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/m4a")
        .join(format!("{name}.m4a"))
}

pub fn fixture_sample(frame: i64, channel: i64, bits: u32) -> i64 {
    let amp = 1_i64 << (bits - 2);
    let saw = (frame * (channel + 1) * 97) % (2 * amp) - amp;
    let noise = ((frame * 7919 + channel * 104_729) * 2_654_435_761 % 4_294_967_296) % 64 - 32;
    saw + noise
}

pub fn full_scale(frame: i64, channel: i64, bits: u32) -> i64 {
    let state = (frame * 7919 + channel * 104_729 + 1) * 2_654_435_761 % 4_294_967_296;
    state % (1 << bits) - (1 << (bits - 1))
}

pub fn frames_of(
    channels: usize,
    frames: usize,
    bits: u32,
    signal: fn(i64, i64, u32) -> i64,
) -> Vec<Vec<i32>> {
    (0..frames)
        .map(|frame| {
            (0..channels)
                .map(|channel| signal(frame as i64, channel as i64, bits) as i32)
                .collect()
        })
        .collect()
}

pub fn pcm_bytes(frames: &[Vec<i32>], bits: u32) -> Vec<u8> {
    let mut out = Vec::new();
    for value in frames.iter().flatten() {
        match bits {
            16 => out.extend((*value as i16).to_le_bytes()),
            20 => out.extend(&(value << 4).to_le_bytes()[..3]),
            24 => out.extend(&value.to_le_bytes()[..3]),
            _ => out.extend(value.to_le_bytes()),
        }
    }
    out
}

pub fn boxed(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let mut out = ((body.len() + 8) as u32).to_be_bytes().to_vec();
    out.extend(kind);
    out.extend(body);
    out
}

pub fn full(kind: &[u8; 4], version: u8, body: &[u8]) -> Vec<u8> {
    let mut inner = vec![version, 0, 0, 0];
    inner.extend(body);
    boxed(kind, &inner)
}

#[derive(Clone, Copy)]
pub struct Alac {
    pub rate: u32,
    pub channels: u8,
    pub depth: u8,
    pub frame_length: u32,
}

impl Alac {
    pub fn cookie(&self) -> Vec<u8> {
        let mut out = self.frame_length.to_be_bytes().to_vec();
        out.extend([0, self.depth, 40, 10, 14, self.channels]);
        out.extend(255_u16.to_be_bytes());
        out.extend(0_u32.to_be_bytes());
        out.extend(0_u32.to_be_bytes());
        out.extend(self.rate.to_be_bytes());
        out
    }
}

#[derive(Default)]
pub struct BitWriter {
    bytes: Vec<u8>,
    bits: usize,
}

impl BitWriter {
    pub fn put(&mut self, value: u64, count: u32) {
        for bit in (0..count).rev() {
            if self.bits.is_multiple_of(8) {
                self.bytes.push(0);
            }
            if (value >> bit) & 1 == 1 {
                let last = self.bytes.len() - 1;
                self.bytes[last] |= 0x80 >> (self.bits % 8);
            }
            self.bits += 1;
        }
    }

    pub fn finish(self) -> Vec<u8> {
        self.bytes
    }
}

pub fn element_header(out: &mut BitWriter, tag: u32, partial: Option<usize>, escape: bool) {
    out.put(u64::from(tag), 3);
    out.put(0, 4);
    out.put(0, 12);
    out.put(u64::from(partial.is_some()) << 3 | u64::from(escape), 4);
    if let Some(count) = partial {
        out.put(count as u64, 32);
    }
}

pub fn verbatim_packet(alac: &Alac, frames: &[Vec<i32>]) -> Vec<u8> {
    let channels = usize::from(alac.channels);
    let order = OUTPUT_ORDER[channels - 1];
    let depth = u32::from(alac.depth);
    let partial = (frames.len() != alac.frame_length as usize).then_some(frames.len());
    let mut out = BitWriter::default();
    let mut channel = 0;
    for tag in ELEMENTS[channels - 1] {
        let streams = if *tag == 1 { 2 } else { 1 };
        element_header(&mut out, *tag, partial, true);
        for frame in frames {
            for stream in 0..streams {
                let value = frame[order[channel + stream]];
                out.put(u64::from(value as u32) & ((1 << depth) - 1), depth);
            }
        }
        channel += streams;
    }
    out.put(7, 3);
    out.finish()
}

pub fn item(key: &[u8; 4], class: u32, payload: &[u8]) -> Vec<u8> {
    let mut data = class.to_be_bytes().to_vec();
    data.extend(0_u32.to_be_bytes());
    data.extend(payload);
    boxed(key, &boxed(b"data", &data))
}

pub fn text_item(key: &[u8; 4], text: &str) -> Vec<u8> {
    item(key, 1, text.as_bytes())
}

pub fn freeform(name: &str, value: &str) -> Vec<u8> {
    let mut mean = vec![0; 4];
    mean.extend(b"com.apple.iTunes");
    let mut label = vec![0; 4];
    label.extend(name.as_bytes());
    let mut data = 1_u32.to_be_bytes().to_vec();
    data.extend(0_u32.to_be_bytes());
    data.extend(value.as_bytes());
    boxed(
        b"----",
        &[
            boxed(b"mean", &mean),
            boxed(b"name", &label),
            boxed(b"data", &data),
        ]
        .concat(),
    )
}

pub fn hdlr(kind: &[u8; 4]) -> Vec<u8> {
    let mut body = vec![0; 4];
    body.extend(kind);
    body.extend([0; 13]);
    full(b"hdlr", 0, &body)
}

pub fn audio_entry(kind: &[u8; 4], alac: &Alac, version: u16, children: &[u8]) -> Vec<u8> {
    let mut body = vec![0; 6];
    body.extend(1_u16.to_be_bytes());
    body.extend(version.to_be_bytes());
    body.extend([0; 6]);
    body.extend(u16::from(alac.channels).to_be_bytes());
    body.extend(u16::from(alac.depth.min(16)).to_be_bytes());
    body.extend([0; 4]);
    body.extend((alac.rate.min(65_535) << 16).to_be_bytes());
    body.extend(vec![0; [0, 16, 36][usize::from(version.min(2))]]);
    body.extend(children);
    boxed(kind, &body)
}

pub fn video_trak() -> Vec<u8> {
    boxed(b"trak", &boxed(b"mdia", &hdlr(b"vide")))
}

pub struct M4a {
    pub entry: Vec<u8>,
    pub packets: Vec<Vec<u8>>,
    pub durations: Vec<u32>,
    pub timescale: u32,
    pub movie_timescale: u32,
    pub edits: Option<(u8, Vec<(u64, i64)>)>,
    pub ilst: Vec<Vec<u8>>,
    pub extra_traks: Vec<Vec<u8>>,
    pub stbl_extra: Vec<Vec<u8>>,
    pub per_chunk: usize,
    pub co64: bool,
    pub moov_first: bool,
    pub meta_full_box: bool,
    pub top_extra: Vec<Vec<u8>>,
}

impl M4a {
    pub fn new(alac: Alac, frames: &[Vec<i32>]) -> Self {
        let packets: Vec<_> = frames
            .chunks(alac.frame_length as usize)
            .map(|chunk| verbatim_packet(&alac, chunk))
            .collect();
        let durations = frames
            .chunks(alac.frame_length as usize)
            .map(|chunk| chunk.len() as u32)
            .collect();
        Self {
            entry: audio_entry(b"alac", &alac, 0, &full(b"alac", 0, &alac.cookie())),
            packets,
            durations,
            timescale: alac.rate,
            movie_timescale: 1000,
            edits: None,
            ilst: Vec::new(),
            extra_traks: Vec::new(),
            stbl_extra: Vec::new(),
            per_chunk: 3,
            co64: false,
            moov_first: true,
            meta_full_box: true,
            top_extra: Vec::new(),
        }
    }

    fn table(kind: &[u8; 4], count: usize, entries: &[u8]) -> Vec<u8> {
        let mut body = (count as u32).to_be_bytes().to_vec();
        body.extend(entries);
        full(kind, 0, &body)
    }

    fn moov(&self, mdat_data: u64) -> Vec<u8> {
        let per_chunk = self.per_chunk.max(1);
        let chunks: Vec<_> = self.packets.chunks(per_chunk).collect();
        let mut offsets = Vec::new();
        let mut at = mdat_data;
        for chunk in &chunks {
            offsets.push(at);
            at += chunk.iter().map(|packet| packet.len() as u64).sum::<u64>();
        }
        let mut runs: Vec<u8> = Vec::new();
        let mut run_count = 0;
        let mut previous = None;
        for (index, chunk) in chunks.iter().enumerate() {
            if previous != Some(chunk.len()) {
                runs.extend((index as u32 + 1).to_be_bytes());
                runs.extend((chunk.len() as u32).to_be_bytes());
                runs.extend(1_u32.to_be_bytes());
                run_count += 1;
                previous = Some(chunk.len());
            }
        }
        let stts: Vec<u8> = self
            .durations
            .iter()
            .flat_map(|duration| [1_u32.to_be_bytes(), duration.to_be_bytes()].concat())
            .collect();
        let mut stsz = 0_u32.to_be_bytes().to_vec();
        stsz.extend((self.packets.len() as u32).to_be_bytes());
        for packet in &self.packets {
            stsz.extend((packet.len() as u32).to_be_bytes());
        }
        let chunk_offsets = if self.co64 {
            let entries: Vec<u8> = offsets.iter().flat_map(|at| at.to_be_bytes()).collect();
            Self::table(b"co64", offsets.len(), &entries)
        } else {
            let entries: Vec<u8> = offsets
                .iter()
                .flat_map(|at| (*at as u32).to_be_bytes())
                .collect();
            Self::table(b"stco", offsets.len(), &entries)
        };
        let mut stbl = vec![
            Self::table(b"stsd", 1, &self.entry),
            Self::table(b"stts", self.durations.len(), &stts),
            Self::table(b"stsc", run_count, &runs),
            full(b"stsz", 0, &stsz),
            chunk_offsets,
        ];
        stbl.extend(self.stbl_extra.iter().cloned());
        let total: u64 = self.durations.iter().map(|d| u64::from(*d)).sum();
        let mut mdhd = vec![0; 8];
        mdhd.extend(self.timescale.to_be_bytes());
        mdhd.extend((total as u32).to_be_bytes());
        mdhd.extend([0; 4]);
        let mdia = [
            full(b"mdhd", 0, &mdhd),
            hdlr(b"soun"),
            boxed(b"minf", &boxed(b"stbl", &stbl.concat())),
        ]
        .concat();
        let mut trak = vec![full(b"tkhd", 0, &[0; 80])];
        if let Some((version, edits)) = &self.edits {
            let mut body = (edits.len() as u32).to_be_bytes().to_vec();
            for (duration, media) in edits {
                if *version == 1 {
                    body.extend(duration.to_be_bytes());
                    body.extend(media.to_be_bytes());
                } else {
                    body.extend((*duration as u32).to_be_bytes());
                    body.extend((*media as i32).to_be_bytes());
                }
                body.extend(1_u16.to_be_bytes());
                body.extend(0_u16.to_be_bytes());
            }
            trak.push(boxed(b"edts", &full(b"elst", *version, &body)));
        }
        trak.push(boxed(b"mdia", &mdia));
        let mut mvhd = vec![0; 8];
        mvhd.extend(self.movie_timescale.to_be_bytes());
        mvhd.extend([0; 84]);
        let mut moov = vec![full(b"mvhd", 0, &mvhd), boxed(b"trak", &trak.concat())];
        moov.extend(self.extra_traks.iter().cloned());
        if !self.ilst.is_empty() {
            let inner = [hdlr(b"mdir"), boxed(b"ilst", &self.ilst.concat())].concat();
            let meta = if self.meta_full_box {
                full(b"meta", 0, &inner)
            } else {
                boxed(b"meta", &inner)
            };
            moov.push(boxed(b"udta", &meta));
        }
        boxed(b"moov", &moov.concat())
    }

    pub fn build(&self) -> Vec<u8> {
        let ftyp = boxed(b"ftyp", b"M4A \0\0\0\0M4A mp42isom");
        let mdat = boxed(b"mdat", &self.packets.concat());
        let extra = self.top_extra.concat();
        let head = (ftyp.len() + extra.len()) as u64;
        if self.moov_first {
            let moov_len = self.moov(0).len() as u64;
            let moov = self.moov(head + moov_len + 8);
            [ftyp, extra, moov, mdat].concat()
        } else {
            let moov = self.moov(head + 8);
            [ftyp, extra, mdat, moov].concat()
        }
    }
}

pub fn stereo(frames: usize) -> (Alac, Vec<Vec<i32>>) {
    let alac = Alac {
        rate: 44_100,
        channels: 2,
        depth: 16,
        frame_length: 1024,
    };
    (alac, frames_of(2, frames, 16, fixture_sample))
}

pub fn write(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, bytes).unwrap();
    path
}

pub fn decode_to_wav(input: &Path) -> Result<Vec<u8>, iqleb_core::IqlebError> {
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("out.wav");
    run(input, &output, iqleb_core::OutputFormat::Wav)?;
    Ok(parse_wav(&std::fs::read(output).unwrap()).data)
}

pub fn decode_bytes(bytes: &[u8]) -> Result<Vec<u8>, iqleb_core::IqlebError> {
    let dir = tempfile::tempdir().unwrap();
    decode_to_wav(&write(dir.path(), "in.m4a", bytes))
}
