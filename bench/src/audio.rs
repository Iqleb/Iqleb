use crate::support::{ensure, with_conversions, Rng};
use iqleb_core::OutputFormat;
use std::path::{Path, PathBuf};

const SAMPLE_RATE: u32 = 44_100;
const CHANNELS: u16 = 2;
const SECONDS: u32 = 2;

pub fn audio_wav() -> PathBuf {
    ensure("audio.wav", write_wav)
}

pub fn audio_fixtures() -> Vec<(&'static str, PathBuf)> {
    with_conversions("wav", audio_wav(), "audio", &audio_targets())
}

pub fn audio_targets() -> [OutputFormat; 5] {
    [
        OutputFormat::Wav,
        OutputFormat::Flac,
        OutputFormat::Aiff,
        OutputFormat::Au,
        OutputFormat::M4a,
    ]
}

fn write_wav(path: &Path) {
    let block = CHANNELS * 2;
    let data_bytes = SAMPLE_RATE * SECONDS * u32::from(block);
    let mut out = b"RIFF".to_vec();
    out.extend((36 + data_bytes).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend(CHANNELS.to_le_bytes());
    out.extend(SAMPLE_RATE.to_le_bytes());
    out.extend((SAMPLE_RATE * u32::from(block)).to_le_bytes());
    out.extend(block.to_le_bytes());
    out.extend(16u16.to_le_bytes());
    out.extend(b"data");
    out.extend(data_bytes.to_le_bytes());
    let mut rng = Rng::new(13);
    for frame in 0..SAMPLE_RATE * SECONDS {
        for channel in 0..u32::from(CHANNELS) {
            let ramp = (frame * (100 + channel * 37) % 20_000) as i32 - 10_000;
            let noise = rng.below(512) as i32 - 256;
            out.extend(((ramp + noise) as i16).to_le_bytes());
        }
    }
    std::fs::write(path, out).expect("write wav");
}
