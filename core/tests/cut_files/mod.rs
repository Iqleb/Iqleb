mod sources;

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use iqleb_core::convert;

use crate::common::cut_file::{says_content_is_missing, silent_cut};
use crate::common::options::options_for;
use crate::common::parallel;
use sources::{Origin, Source, SOURCES};

const PIECES: usize = 24;

fn extension_of(source: &Source) -> &str {
    let dots = match source.origin {
        Origin::Written(format) => return format.extension(),
        _ if source.name.contains(".csv.") => 2,
        _ => 1,
    };
    let start = source.name.rmatch_indices('.').nth(dots - 1);
    start.map_or(source.name, |(dot, _)| &source.name[dot + 1..])
}

fn write_whole(source: &Source, directory: &Path) -> PathBuf {
    let whole = directory.join(format!("whole.{}", extension_of(source)));
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(source.name);
    match source.origin {
        Origin::Fixture => drop(std::fs::copy(fixture, &whole).unwrap()),
        Origin::Written(format) => drop(
            convert(&fixture, &whole, &options_for(format), |_| {})
                .unwrap_or_else(|error| panic!("{} to {format:?}: {error}", source.name)),
        ),
        Origin::Text(content) => std::fs::write(&whole, content).unwrap(),
        Origin::Built(write) => write(&whole),
    }
    whole
}

fn silent_pieces(source: &Source) -> Vec<String> {
    let directory = tempfile::tempdir().unwrap();
    let whole = write_whole(source, directory.path());
    let extension = extension_of(source);
    let bytes = std::fs::read(&whole).unwrap();
    let output = directory
        .path()
        .join(format!("output.{}", source.to.extension()));
    let name = format!("{} as {extension}", source.name);
    let report = convert(&whole, &output, &options_for(source.to), |_| {})
        .unwrap_or_else(|error| panic!("{name}: {error}"));
    assert!(!says_content_is_missing(&report), "{name}");
    let piece = directory.path().join(format!("piece.{extension}"));
    (1..PIECES)
        .map(|place| bytes.len() * place / PIECES)
        .chain([bytes.len() - 1])
        .filter_map(|cut| {
            std::fs::write(&piece, &bytes[..cut]).unwrap();
            let seen = convert(&piece, &output, &options_for(source.to), |_| {})
                .map_or(true, |report| says_content_is_missing(&report));
            silent_cut(extension, &bytes, cut, seen).map(|problem| format!("{name}: {problem}"))
        })
        .collect()
}

#[test]
fn a_cut_file_is_refused_or_carries_a_note_unless_a_rule_allows_silence() {
    let found = Mutex::new(Vec::new());
    parallel::for_each(SOURCES, |source| {
        let pieces = silent_pieces(source);
        found.lock().unwrap().extend(pieces);
    });
    let found = found.into_inner().unwrap();
    assert!(found.is_empty(), "{}", found.join("\n"));
}
