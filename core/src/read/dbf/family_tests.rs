use crate::test_support::Xorshift;
use std::path::{Path, PathBuf};

use arrow::array::AsArray;

use super::open_with;
use crate::format::CsvOptions;
use crate::read::guard::{Budget, MAX_RESOLVED_TEXT_RATIO, TEST_FLOOR};
use crate::IqlebError;

const RECORDS: u64 = 250;

fn text(rng: &mut Xorshift) -> Vec<u8> {
    let length = 16 * 1024 + (rng.next() % 1024) as usize;
    (0..length)
        .map(|_| b'a' + (rng.next() % 26) as u8)
        .collect()
}

fn dbase_family(dir: &Path, seed: u64, records: u64, fields: u16) -> (PathBuf, u64) {
    let mut family = Xorshift(seed);
    let mut memo = vec![0u8; 512];
    memo[..4].copy_from_slice(&2u32.to_le_bytes());
    memo.extend(text(&mut family));
    memo.extend_from_slice(&[0x1A, 0x1A]);
    let mut table = vec![0u8; 32];
    table[0] = 0x83;
    table[4..8].copy_from_slice(&(records as u32).to_le_bytes());
    table[8..10].copy_from_slice(&(33 + 32 * fields).to_le_bytes());
    table[10..12].copy_from_slice(&(1 + 10 * fields).to_le_bytes());
    table[29] = 0x03;
    for field in 0..fields {
        let mut descriptor = [0u8; 32];
        let name = format!("F{field}");
        descriptor[..name.len()].copy_from_slice(name.as_bytes());
        descriptor[11] = b'M';
        descriptor[16] = 10;
        table.extend_from_slice(&descriptor);
    }
    table.push(0x0D);
    let row = format!(" {}", format!("{:>10}", 1).repeat(usize::from(fields)));
    table.extend(row.repeat(records as usize).into_bytes());
    table.push(0x1A);
    let path = dir.join("family.dbf");
    std::fs::write(&path, &table).unwrap();
    std::fs::write(dir.join("family.dbt"), &memo).unwrap();
    (path, (table.len() + memo.len()) as u64)
}

fn converts_within(path: &Path, limit: u64) -> bool {
    let outcome = open_with(path, &CsvOptions::default(), Budget::new(path, limit))
        .and_then(|mut source| source.batches.try_for_each(|batch| batch.map(drop)));
    match outcome {
        Ok(()) => true,
        Err(IqlebError::NeedsMemory { .. }) => false,
        Err(other) => panic!("{other}"),
    }
}

fn charged_and_held(seed: u64, fields: u16) -> (u64, u64) {
    let dir = tempfile::tempdir().unwrap();
    let (path, _) = dbase_family(dir.path(), seed, 1, fields);
    let source = open_with(&path, &CsvOptions::default(), Budget::new(&path, 1 << 32)).unwrap();
    let held = source
        .batches
        .flat_map(|batch| batch.unwrap().columns().to_vec())
        .map(|column| column.as_string::<i32>().values().len() as u64)
        .sum();
    let (mut refused, mut converted) = (0, 1u64 << 32);
    while converted - refused > 1 {
        let middle = refused + (converted - refused) / 2;
        if converts_within(&path, middle) {
            converted = middle;
        } else {
            refused = middle;
        }
    }
    (converted, held)
}

#[test]
fn the_dbase_family_charges_the_budget_for_what_a_batch_holds() {
    let (charged, held) = charged_and_held(7, 4);
    let (charged_more, held_more) = charged_and_held(7, 32);
    assert!(charged >= held, "{charged} charged for {held} held");
    assert!(
        charged_more >= held_more,
        "{charged_more} charged for {held_more} held"
    );
    assert!(
        charged_more <= 8 * charged + 4096,
        "{charged_more} against {charged}"
    );
}

#[test]
fn seeded_dbase_family_decodes_within_a_fixed_multiple_of_its_input() {
    TEST_FLOOR.with(|floor| floor.set(Some(1 << 20)));
    for (seed, records) in [(7, RECORDS), (11, RECORDS * 8)] {
        let dir = tempfile::tempdir().unwrap();
        let (path, input_len) = dbase_family(dir.path(), seed, records, 1);
        let source = open_with(&path, &CsvOptions::default(), Budget::new(&path, 1 << 32)).unwrap();
        let mut decoded = 0u64;
        let mut refused = false;
        for batch in source.batches {
            match batch {
                Ok(batch) => decoded += batch.column(0).as_string::<i32>().values().len() as u64,
                Err(IqlebError::DecompressionBomb { .. }) => {
                    refused = true;
                    break;
                }
                Err(other) => panic!("{other}"),
            }
        }
        assert!(
            decoded <= input_len * MAX_RESOLVED_TEXT_RATIO,
            "{records} records decoded {decoded} bytes from {input_len}"
        );
        assert_eq!(refused, records > RECORDS, "{records} records");
    }
}
