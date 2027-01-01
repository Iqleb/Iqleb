use crate::common::cut_file::assert_cut_is_seen;
use crate::common::options::options_for;
use crate::common::parallel;
use iqleb_core::{convert, IqlebError, OutputFormat};
use std::fs;
use std::path::Path;

const LIBRARY_TEXT: [&str; 7] = [
    "ZipError",
    "invalid Zip archive",
    "corrupt deflate",
    "invalid deflate",
    "checksum",
    "invalid attribute",
    "invalid utf-8",
];
const KEPT_TEXT: [&str; 2] = [
    "Password required to decrypt",
    "compression method not supported",
];

fn field(error: &IqlebError, key: &str) -> String {
    error
        .fields()
        .into_iter()
        .find(|(name, _)| *name == key)
        .map(|(_, value)| value)
        .unwrap_or_default()
}

fn offence(error: &IqlebError) -> Option<String> {
    let text = error.to_string();
    let io = field(error, "code") == "io";
    let kept = KEPT_TEXT.iter().any(|kept| text.contains(kept));
    let library = LIBRARY_TEXT
        .iter()
        .any(|word| text.to_lowercase().contains(&word.to_lowercase()));
    let foreign = field(error, "detailTag") == "foreign" && !io;
    ((library || foreign) && !kept).then(|| format!("{}: {text}", field(error, "detailTag")))
}

fn check(
    bytes: &[u8],
    label: &str,
    input: &Path,
    to: OutputFormat,
    offenders: &mut Vec<String>,
) -> bool {
    fs::write(input, bytes).expect("write damaged package");
    let output = input.with_extension(to.extension());
    let refusal = convert(input, &output, &options_for(to), |_| {}).err();
    if let Some(text) = refusal.as_ref().and_then(offence) {
        offenders.push(format!("{label}: {text}"));
    }
    refusal.is_some()
}

pub fn sweep(test: &str, extension: &str, to: OutputFormat, original: &[u8]) {
    let swept = parallel::in_processes(test, 0..original.len(), |indexes| {
        sweep_indexes(extension, to, original, indexes)
    });
    assert!(swept.is_none_or(|swept| swept == original.len()));
}

fn sweep_indexes(
    extension: &str,
    to: OutputFormat,
    original: &[u8],
    indexes: impl Iterator<Item = usize>,
) -> usize {
    let directory = tempfile::tempdir().expect("scratch directory");
    let input = directory.path().join(format!("damaged.{extension}"));
    fs::write(&input, original).expect("write package");
    let output = input.with_extension(to.extension());
    convert(&input, &output, &options_for(to), |_| {}).expect("intact package");
    let mut offenders = Vec::new();
    let mut swept = 0;
    for index in indexes {
        swept += 1;
        let mut flipped = original.to_vec();
        flipped[index] ^= 0xff;
        check(
            &flipped,
            &format!("flip {index}"),
            &input,
            to,
            &mut offenders,
        );
        let seen = check(
            &original[..index],
            &format!("cut {index}"),
            &input,
            to,
            &mut offenders,
        );
        assert_cut_is_seen(extension, original, index, seen);
    }
    assert!(
        offenders.is_empty(),
        "{} offenders\n{}",
        offenders.len(),
        offenders.join("\n")
    );
    swept
}
