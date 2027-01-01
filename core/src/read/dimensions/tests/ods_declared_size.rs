use super::ods::ODS_SCAN_BYTES;
use super::*;
use std::io::Write;

const GIB: u64 = 1024 * 1024 * 1024;

fn ods_declaring(path: &Path, declared: u32) {
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    zip.start_file("content.xml", options).unwrap();
    zip.write_all(b"<office:document-content/>").unwrap();
    let mut bytes = zip.finish().unwrap().into_inner();
    let central = bytes
        .windows(4)
        .position(|window| window == [0x50, 0x4b, 0x01, 0x02])
        .unwrap();
    bytes[22..26].copy_from_slice(&declared.to_le_bytes());
    bytes[central + 24..central + 28].copy_from_slice(&declared.to_le_bytes());
    std::fs::write(path, bytes).unwrap();
}

#[test]
fn a_declared_size_deflate_cannot_reach_is_damaged_past_the_ceiling_of_every_budget() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("lie.ods");
    for budget in [ODS_SCAN_BYTES, GIB, 3 * GIB] {
        let ceiling = ods_content_ceiling(budget);
        for declared in [ceiling + 1, ceiling + GIB] {
            let declared = declared.min(u32::MAX as u64) as u32;
            ods_declaring(&path, declared);
            let error = check_ods_document(&path, budget).expect_err("a lie must be refused");
            assert_eq!(error.kind(), "invalid-data", "{declared} {budget}: {error}");
            assert!(!error.to_string().contains("memory"), "{error}");
        }
    }
}
