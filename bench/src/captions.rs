use crate::support::{ensure, with_conversions, word, Rng};
use iqleb_core::OutputFormat;
use std::io::Write;
use std::path::{Path, PathBuf};

const CUES: u64 = 2_000;

pub fn captions_srt() -> PathBuf {
    ensure("captions.srt", write_srt)
}

pub fn caption_fixtures() -> Vec<(&'static str, PathBuf)> {
    with_conversions("srt", captions_srt(), "captions", &caption_targets())
}

pub fn caption_targets() -> [OutputFormat; 4] {
    [
        OutputFormat::Srt,
        OutputFormat::Vtt,
        OutputFormat::Ass,
        OutputFormat::Lrc,
    ]
}

fn timestamp(millis: u64) -> String {
    format!(
        "{:02}:{:02}:{:02},{:03}",
        millis / 3_600_000,
        millis / 60_000 % 60,
        millis / 1_000 % 60,
        millis % 1_000
    )
}

fn write_srt(path: &Path) {
    let mut out = crate::support::create(path);
    let mut rng = Rng::new(17);
    for cue in 0..CUES {
        let start = cue * 2_500;
        writeln!(
            out,
            "{}\n{} --> {}\n{} {} {}\n{} {}\n",
            cue + 1,
            timestamp(start),
            timestamp(start + 2_000),
            word(&mut rng),
            word(&mut rng),
            word(&mut rng),
            word(&mut rng),
            word(&mut rng),
        )
        .expect("write srt");
    }
    out.flush().expect("flush srt");
}
