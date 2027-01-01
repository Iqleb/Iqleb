use crate::OutputFormat;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AudioKeeps {
    pub max_bit_depth: u16,
    pub companded_max_bit_depth: Option<u16>,
    pub tags: &'static [&'static str],
}

const EVERY_TAG: &[&str] = &[
    "title",
    "artist",
    "album",
    "album artist",
    "track",
    "disc",
    "year",
    "genre",
    "comment",
    "cover art",
];
const TEXT_TAGS: &[&str] = &[
    "title", "artist", "album", "track", "year", "genre", "comment",
];

pub fn audio_target_keeps(target: OutputFormat) -> Option<AudioKeeps> {
    let (max_bit_depth, tags) = match target {
        OutputFormat::Flac | OutputFormat::M4a => (32, EVERY_TAG),
        OutputFormat::Aiff => (64, &["title", "artist", "comment"][..]),
        OutputFormat::Wav | OutputFormat::Caf | OutputFormat::Au => (64, TEXT_TAGS),
        _ => return None,
    };
    Some(AudioKeeps {
        max_bit_depth,
        companded_max_bit_depth: (target == OutputFormat::Au).then_some(16),
        tags,
    })
}

crate::matrix::matrix_row!(
    MP3_ROW,
    [Mp3],
    [Wav: Beta, Aiff: Beta, Flac: Beta, M4a: Beta, Caf: Beta, Au: Beta]
);
crate::matrix::matrix_row!(
    OGG_VORBIS_ROW,
    [OggVorbis],
    [Wav: Beta, Aiff: Beta, Flac: Beta, M4a: Beta, Caf: Beta, Au: Beta]
);
crate::matrix::matrix_row!(
    M4A_ROW,
    [M4a],
    [Wav: Beta, Aiff: Beta, Flac: Beta, M4a: Beta, Caf: Beta, Au: Beta]
);
crate::matrix::matrix_row!(
    CAF_ROW,
    [Caf],
    [Wav: Beta, Aiff: Beta, Flac: Beta, M4a: Beta, Caf: Beta, Au: Beta]
);
crate::matrix::matrix_row!(
    AU_ROW,
    [Au],
    [Wav: Beta, Aiff: Beta, Flac: Beta, M4a: Beta, Caf: Beta, Au: Beta]
);
