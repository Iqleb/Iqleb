use iqleb_core::archive::{open_reader_with, ArchiveFormat, ArchiveLimits, ReadError, Refusal};
use iqleb_core::ConversionCancellation;

use super::sevenz_support::{fixture, Layout, FIXTURES};

fn open(path: &std::path::Path, memory: usize) -> Result<(), ReadError> {
    let limits = ArchiveLimits {
        memory_bytes: Some(memory),
        ..ArchiveLimits::default()
    };
    open_reader_with(
        ArchiveFormat::SevenZ,
        path,
        &limits,
        &ConversionCancellation::new(),
    )
    .map(|_| ())
}

#[test]
fn a_header_over_the_memory_budget_is_refused_when_the_file_is_opened() {
    let mut layout = Layout::one_file(&[0], &[], Vec::new(), 0);
    layout.sizes = vec![0; 50_000];
    layout.names = vec!["a".to_string(); 50_000];
    layout.empty_streams = vec![false; 50_000];
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("many.7z");
    std::fs::write(&path, layout.build()).unwrap();
    open(&path, 64 << 20).unwrap();
    assert!(matches!(
        open(&path, 4 << 20),
        Err(ReadError::Refused(Refusal::Memory { .. }))
    ));
}

#[test]
fn the_header_of_an_ordinary_file_needs_little_memory() {
    for (name, _) in FIXTURES {
        open(&fixture(name), 8 << 20).unwrap_or_else(|error| panic!("{name}: {error}"));
    }
}
