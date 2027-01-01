use crate::CORPUS_VERSION;
use iqleb_core::{convert, ConvertOptions, OutputFormat};
use std::fs;
use std::path::{Path, PathBuf};

pub fn corpus_dir() -> PathBuf {
    target_dir().join("bench-corpus").join(CORPUS_VERSION)
}

pub fn scratch_dir() -> PathBuf {
    let dir = target_dir().join("bench-corpus").join("scratch");
    fs::create_dir_all(&dir).expect("create scratch dir");
    dir
}

fn target_dir() -> PathBuf {
    std::env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../target"))
}

pub(super) fn ensure(name: &str, generate: impl FnOnce(&Path)) -> PathBuf {
    let dir = corpus_dir();
    fs::create_dir_all(&dir).expect("create corpus dir");
    let path = dir.join(name);
    if path.exists() {
        return path;
    }
    let tmp = dir.join(format!("tmp-{name}"));
    generate(&tmp);
    fs::rename(&tmp, &path).expect("move corpus file into place");
    path
}

pub fn file_size(path: &Path) -> u64 {
    fs::metadata(path).expect("corpus file exists").len()
}

pub fn convert_to(input: &Path, output: &Path, to: OutputFormat) -> u64 {
    let options = ConvertOptions {
        to,
        ..Default::default()
    };
    convert(input, output, &options, |_| {})
        .expect("corpus conversion succeeds")
        .rows
}

pub(super) fn converted(name: &str, source: PathBuf, to: OutputFormat) -> PathBuf {
    ensure(name, |path| {
        convert_to(&source, path, to);
    })
}

pub(super) fn with_conversions(
    label: &'static str,
    source: PathBuf,
    stem: &str,
    targets: &[OutputFormat],
) -> Vec<(&'static str, PathBuf)> {
    let mut fixtures = vec![(label, source.clone())];
    for &to in targets.iter().filter(|to| to.extension() != label) {
        let name = format!("{stem}.{}", to.extension());
        fixtures.push((to.extension(), converted(&name, source.clone(), to)));
    }
    fixtures
}

pub(super) fn create(path: &Path) -> std::io::BufWriter<fs::File> {
    std::io::BufWriter::new(fs::File::create(path).expect("create corpus file"))
}

pub(super) struct Rng(u64);

impl Rng {
    pub(super) fn new(seed: u64) -> Self {
        Self(seed)
    }

    pub(super) fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    pub(super) fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

pub(super) const WORDS: &[&str] = &[
    "amber", "basalt", "cobalt", "dune", "ember", "fjord", "granite", "harbor", "indigo",
    "juniper", "krill", "lagoon", "meadow", "nimbus", "onyx", "prairie", "quartz", "reef", "sable",
    "tundra",
];

pub(super) fn word(rng: &mut Rng) -> &'static str {
    WORDS[rng.below(WORDS.len() as u64) as usize]
}

pub(super) fn date(rng: &mut Rng) -> String {
    format!(
        "20{:02}-{:02}-{:02}",
        20 + rng.below(6),
        1 + rng.below(12),
        1 + rng.below(28)
    )
}
