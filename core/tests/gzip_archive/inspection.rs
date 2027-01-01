use super::support::staged;

#[test]
fn inspecting_a_gz_reports_one_deflated_file() {
    let dir = tempfile::tempdir().unwrap();
    let input = staged(dir.path(), "gzip-blob.bin.gz", "blob.bin.gz");
    let info = iqleb_core::inspect(&input, None).unwrap();
    let archive = info.archive.expect("an archive inspection");
    assert_eq!(archive.format, "GZIP");
    assert_eq!(
        (archive.entries, archive.files, archive.directories),
        (1, 1, 0)
    );
    assert_eq!(archive.declared_bytes, 16_384);
    assert_eq!(archive.compressed_bytes, Some(429));
    assert_eq!(archive.methods, ["deflate"]);
    assert_eq!(archive.top_level, ["blob.bin"]);
    assert!(!archive.encrypted);
}
