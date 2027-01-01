use std::fs::File;
use std::io::Write;

use zip::write::SimpleFileOptions;
use zip::CompressionMethod;

use super::super::guard::Budget;
use super::kmz::read;
use crate::IqlebError;

const LAYER: &str = "<kml/>";
const LAYER_DEFLATED_BYTES: u64 = 8;

fn main_document() -> String {
    let link = "<NetworkLink><Link><href>a.kml</href></Link></NetworkLink>";
    format!("<kml>{link}{link}</kml>")
}

fn read_linked_twice(
    layer_method: CompressionMethod,
    ceiling: u64,
    memory: u64,
) -> Result<(), IqlebError> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("links.kmz");
    let mut zip = zip::ZipWriter::new(File::create(&path).unwrap());
    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    zip.start_file("doc.kml", stored).unwrap();
    zip.write_all(main_document().as_bytes()).unwrap();
    zip.start_file("a.kml", stored.compression_method(layer_method))
        .unwrap();
    zip.write_all(LAYER.as_bytes()).unwrap();
    zip.finish().unwrap();
    let budget = Budget::new(&path, memory);
    read(&path, File::open(&path).unwrap(), ceiling, &budget).map(|_| ())
}

fn total_bytes(layer: u64) -> u64 {
    main_document().len() as u64 + 2 * layer
}

#[test]
fn every_read_of_a_repeated_link_counts_its_larger_size_toward_the_expansion_ceiling() {
    for (method, layer) in [
        (CompressionMethod::Stored, LAYER.len() as u64),
        (CompressionMethod::Deflated, LAYER_DEFLATED_BYTES),
    ] {
        read_linked_twice(method, total_bytes(layer), u64::MAX).unwrap();
        let error = read_linked_twice(method, total_bytes(layer) - 1, u64::MAX).unwrap_err();
        assert!(
            matches!(error, IqlebError::DecompressionBomb { .. }),
            "{error}"
        );
    }
}

#[test]
fn every_linked_document_stays_charged_to_the_memory_budget() {
    let trees = total_bytes(LAYER.len() as u64) * super::MEMORY_FACTOR;
    read_linked_twice(CompressionMethod::Stored, u64::MAX, trees).unwrap();
    let error = read_linked_twice(CompressionMethod::Stored, u64::MAX, trees - 1).unwrap_err();
    assert!(error.to_string().contains("memory"), "{error}");
}
