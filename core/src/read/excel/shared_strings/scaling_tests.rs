use crate::test_support::Lcg;
use std::io::Write;
use std::sync::atomic::AtomicU64;

use super::{from_temp_file, SharedStrings, SPOOL_BYTES_READ};

fn xlsx_reader_family(seed: u64, n: usize) -> (SharedStrings, Vec<u32>, u64) {
    let mut rng = Lcg(seed);
    let mut xml = String::from("<sst>");
    for i in 0..12_000 {
        xml.push_str(&format!("<si><t>f{i}</t></si>"));
    }
    let heavy = 4;
    for _ in 0..heavy {
        xml.push_str("<si>");
        for _ in 0..n * 4 {
            xml.push_str("<r><rPr/></r>");
        }
        xml.push_str("<t>x</t></si>");
    }
    xml.push_str("</sst>");
    let mut temp = tempfile::tempfile().unwrap();
    temp.write_all(xml.as_bytes()).unwrap();
    let len = xml.len() as u64;
    let table = from_temp_file(temp).unwrap();
    let mut refs: Vec<u32> = (0..12_000).collect();
    refs.extend((0..n * 8).map(|_| 12_000 + (rng.next() % heavy) as u32));
    (table, refs, len)
}

fn steps(seed: u64, n: usize) -> u64 {
    let (table, refs, len) = xlsx_reader_family(seed, n);
    let charged = AtomicU64::new(0);
    let mut reader = table.reader(&charged, 16 * len, len);
    for &index in refs.iter().take(12_000) {
        reader.resolve(index).unwrap();
    }
    SPOOL_BYTES_READ.set(0);
    for &index in refs.iter().skip(12_000) {
        if reader.resolve(index).is_err() {
            break;
        }
    }
    SPOOL_BYTES_READ.get()
}

#[test]
fn xlsx_reader_shared_string_work_is_linear_at_n_and_8n() {
    for seed in [1, 2, 3] {
        let at_n = steps(seed, 64);
        let at_8n = steps(seed, 512);
        assert!(at_n > 0, "seed {seed}: nothing was counted");
        assert!(at_8n > at_n, "seed {seed}: {at_n} vs {at_8n}");
        assert!(
            at_8n <= 8 * at_n + 1_000_000,
            "seed {seed}: {at_n} vs {at_8n}"
        );
    }
}
