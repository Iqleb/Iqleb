use iqleb_core::{InputFormat, OutputFormat};

use super::super::audio_m4a::support::{frames_of, Alac, M4a};
use super::caf_codecs::{alac_caf, pakt};
use super::mp3_payload::caf_mp3;
use super::support::*;

#[derive(Clone, Copy, Debug)]
pub enum Reader {
    AuPcm,
    AuMuLaw,
    CafPcm,
    CafAlac,
    CafFlac,
    CafMp3,
    M4aAlac,
}

pub const READERS: [Reader; 7] = [
    Reader::AuPcm,
    Reader::AuMuLaw,
    Reader::CafPcm,
    Reader::CafAlac,
    Reader::CafFlac,
    Reader::CafMp3,
    Reader::M4aAlac,
];

pub const WRITERS: [OutputFormat; 5] = [
    OutputFormat::Wav,
    OutputFormat::Aiff,
    OutputFormat::Flac,
    OutputFormat::Caf,
    OutputFormat::Au,
];

impl Reader {
    pub fn extension(self) -> &'static str {
        match self {
            Self::AuPcm | Self::AuMuLaw => "au",
            Self::CafPcm | Self::CafAlac | Self::CafFlac | Self::CafMp3 => "caf",
            Self::M4aAlac => "m4a",
        }
    }

    pub fn format(self) -> InputFormat {
        match self {
            Self::AuPcm | Self::AuMuLaw => InputFormat::Au,
            Self::CafPcm | Self::CafAlac | Self::CafFlac | Self::CafMp3 => InputFormat::Caf,
            Self::M4aAlac => InputFormat::M4a,
        }
    }

    pub fn targets(self) -> Vec<OutputFormat> {
        WRITERS
            .into_iter()
            .filter(|format| extension(*format) != self.extension())
            .collect()
    }
}

fn sample_at(frame: i64, channel: i64, _bits: u32) -> i64 {
    (frame * (channel + 3) * 97) % 20_000 - 10_000
}

fn mono_alac() -> Alac {
    Alac {
        rate: 44_100,
        channels: 1,
        depth: 16,
        frame_length: 1024,
    }
}

fn flac_caf(frames: usize) -> Vec<u8> {
    let samples = signal(Depth::S16, 1, frames);
    let dir = tempfile::tempdir().unwrap();
    let flac = flac_from_wav(dir.path(), &wav(44_100, 1, Depth::S16, &samples), 1);
    let mut cookie = b"fLaC".to_vec();
    cookie.extend(flac_block(0, true, &flac_blocks(&flac).remove(0).1));
    let desc = caf_desc(44_100.0, b"flac", 0, 0, 4096, 1, 16);
    caf_file(&[
        caf_chunk(b"desc", &desc),
        caf_chunk(b"kuki", &cookie),
        pakt(frames as i64, 0, 0, &[]),
        caf_data(&flac[flac_audio_start(&flac)..]),
    ])
}

pub fn input(reader: Reader, frames: usize) -> Vec<u8> {
    match reader {
        Reader::AuPcm => au_file(
            AU_S16,
            8_000,
            2,
            &be(&signal(Depth::S16, 2, frames), 2),
            b"",
        ),
        Reader::AuMuLaw => {
            let codes: Vec<u8> = (0..frames).map(|frame| (frame * 7 % 256) as u8).collect();
            au_file(AU_MULAW, 8_000, 1, &codes, b"")
        }
        Reader::CafPcm => caf_pcm(
            44_100,
            2,
            16,
            CAF_LITTLE,
            &signal(Depth::S16, 2, frames),
            &[],
        ),
        Reader::CafAlac => alac_caf(mono_alac(), &frames_of(1, frames, 16, sample_at), 0, false),
        Reader::CafFlac => flac_caf(frames),
        Reader::CafMp3 => caf_mp3(frames),
        Reader::M4aAlac => M4a::new(mono_alac(), &frames_of(1, frames, 16, sample_at)).build(),
    }
}
