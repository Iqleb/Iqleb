use std::io::Write;
use std::sync::atomic::AtomicU64;

use super::from_temp_file_bounded;
use crate::read::guard::budget_order::largest_request_during;

fn largest_request_while_resolving(seed: u64, entries: u32) -> usize {
    let mut xml = String::from("<sst>");
    for i in 0..entries {
        xml.push_str(&format!("<si><t>s{}</t></si>", seed + u64::from(i)));
    }
    xml.push_str("</sst>");
    let mut temp = tempfile::tempfile().unwrap();
    temp.write_all(xml.as_bytes()).unwrap();
    let table = from_temp_file_bounded(temp, 1 << 24, 1 << 20, 0).unwrap();
    let charged = AtomicU64::new(0);
    let mut reader = table.reader(&charged, u64::MAX, 1);
    largest_request_during(|| {
        for index in 0..entries {
            assert_eq!(
                reader.resolve(index).unwrap(),
                format!("s{}", seed + u64::from(index))
            );
        }
    })
}

#[test]
fn xlsx_reader_resolving_holds_bounded_memory_at_n_and_8n() {
    for seed in [1, 2, 3] {
        let at_n = largest_request_while_resolving(seed, 4_096);
        let at_8n = largest_request_while_resolving(seed, 32_768);
        assert!(at_n > 0, "seed {seed}: nothing was counted");
        assert!(at_8n <= at_n, "seed {seed}: {at_n} vs {at_8n}");
    }
}
