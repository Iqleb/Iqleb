use super::short::ALIGNMENT_STEPS;
use super::staged::bof;
use super::staged_short::{boundsheet, stage};
use crate::read::excel::xls::guard::book_tests::xls_book::record;

const BIFF8: u16 = 0x0600;

fn xls_reader_seeded(records: usize) -> Vec<u8> {
    let mut stream = bof(BIFF8, 5);
    let end = stream.len() + records * boundsheet(BIFF8, 0).len();
    for _ in 0..records {
        stream.extend(boundsheet(BIFF8, end));
    }
    stream.extend(record(0x000A, &[]));
    stream.resize(stream.len().max(4096), 0);
    stream
}

fn steps(records: usize) -> u64 {
    ALIGNMENT_STEPS.set(0);
    stage(&xls_reader_seeded(records)).unwrap();
    ALIGNMENT_STEPS.get()
}

#[test]
fn a_seeded_xls_reader_family_takes_linear_steps() {
    let (small, large) = (steps(250), steps(2_000));
    assert!(small >= 250, "{small}");
    assert!(large <= small * 16, "{small} {large}");
}
