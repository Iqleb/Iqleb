use super::unknown_annotation::{decode, ANNOTATION_STEPS};
use std::fs::File;

fn varint(mut value: u64, out: &mut Vec<u8>) {
    while value >= 0x80 {
        out.push((value & 0x7F) as u8 | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}

fn seeded_parquet_annotation_family(columns: usize) -> (tempfile::TempDir, File) {
    let mut footer = vec![0x15, 0x04, 0x19];
    footer.push(0xFC);
    varint(columns as u64 + 1, &mut footer);
    footer.extend_from_slice(&[0x48, 1, b'r', 0x15]);
    varint(columns as u64 * 2, &mut footer);
    footer.push(0);
    for index in 0..columns {
        let name = format!("c{index}");
        footer.push(0x48);
        varint(name.len() as u64, &mut footer);
        footer.extend_from_slice(name.as_bytes());
        footer.extend_from_slice(&[0x25, 42, 0x4C, 0xBC, 0, 0, 0]);
    }
    footer.push(0);
    let mut bytes = b"PAR1".to_vec();
    bytes.extend_from_slice(&footer);
    bytes.extend_from_slice(&(footer.len() as u32).to_le_bytes());
    bytes.extend_from_slice(b"PAR1");
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("family.parquet");
    std::fs::write(&path, bytes).unwrap();
    (dir, File::open(path).unwrap())
}

fn steps_at(columns: usize) -> usize {
    let (_dir, mut file) = seeded_parquet_annotation_family(columns);
    ANNOTATION_STEPS.with(|steps| steps.set(0));
    let (_, ignored) = decode(&mut file).unwrap();
    assert_eq!(ignored.len(), columns);
    ANNOTATION_STEPS.with(|steps| steps.get())
}

#[test]
fn parquet_annotation_rewrite_work_is_linear_at_n_and_8n() {
    let n = steps_at(2_000);
    let eight_n = steps_at(16_000);
    assert!(eight_n <= 8 * n + 4096, "steps(8N)={eight_n} steps(N)={n}");
}
