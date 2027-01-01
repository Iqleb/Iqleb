use crate::common::parquet_footer::{csv_of, encoded, refusal_of, Thrift};

use Thrift::{Binary, List, Struct, I32, I64};

const BROTLI: i32 = 4;
const ZERO_MIB: [u8; 14] = [
    0x5b, 0xff, 0xff, 0x8f, 0x7f, 0x02, 0x20, 0x1e, 0x0b, 0x04, 0x72, 0xef, 0x1f, 0x00,
];
const ZERO_MIB_VALUES: i64 = 1 << 18;
const ZERO_MIB_BYTES: i32 = 1 << 20;
const PAGE_CAP: i32 = 1 << 30;

fn file(declared_size: i32) -> Vec<u8> {
    padded_file(declared_size, 0)
}

fn padded_file(declared_size: i32, padding: usize) -> Vec<u8> {
    let mut body = ZERO_MIB.to_vec();
    body.resize(ZERO_MIB.len() + padding, 0);
    let header = Struct(vec![
        (1, I32(0)),
        (2, I32(declared_size)),
        (3, I32(body.len() as i32)),
        (
            5,
            Struct(vec![
                (1, I32(ZERO_MIB_VALUES as i32)),
                (2, I32(0)),
                (3, I32(3)),
                (4, I32(3)),
            ]),
        ),
    ]);
    let mut page = encoded(&header);
    page.extend_from_slice(&body);
    let schema = List(
        12,
        vec![
            Struct(vec![(4, Binary(b"schema".to_vec())), (5, I32(1))]),
            Struct(vec![(1, I32(1)), (3, I32(0)), (4, Binary(b"r".to_vec()))]),
        ],
    );
    let chunk = Struct(vec![
        (2, I64(4)),
        (
            3,
            Struct(vec![
                (1, I32(1)),
                (2, List(5, vec![I32(0), I32(3)])),
                (3, List(8, vec![Binary(b"r".to_vec())])),
                (4, I32(BROTLI)),
                (5, I64(ZERO_MIB_VALUES)),
                (6, I64(page.len() as i64)),
                (7, I64(page.len() as i64)),
                (9, I64(4)),
            ]),
        ),
    ]);
    let footer = encoded(&Struct(vec![
        (1, I32(1)),
        (2, schema),
        (3, I64(ZERO_MIB_VALUES)),
        (
            4,
            List(
                12,
                vec![Struct(vec![
                    (1, List(12, vec![chunk])),
                    (2, I64(page.len() as i64)),
                    (3, I64(ZERO_MIB_VALUES)),
                ])],
            ),
        ),
        (6, Binary(b"parquet-cpp-arrow version 11.0.0".to_vec())),
    ]));
    let mut out = b"PAR1".to_vec();
    out.extend(page);
    out.extend_from_slice(&footer);
    out.extend_from_slice(&(footer.len() as u32).to_le_bytes());
    out.extend_from_slice(b"PAR1");
    out
}

#[test]
fn a_brotli_page_that_expands_seventy_thousand_fold_converts() {
    let csv = csv_of(&file(ZERO_MIB_BYTES)).unwrap();
    assert_eq!(csv.lines().count() as i64, ZERO_MIB_VALUES + 1);
    assert!(csv.lines().skip(1).all(|line| line == "0"));
}

#[test]
fn a_brotli_page_declaring_more_than_the_page_cap_is_refused_for_memory_not_as_damage() {
    let message = refusal_of(&padded_file(PAGE_CAP + 1, 512));
    assert!(message.contains("Parquet page"), "{message}");
    assert!(!message.contains("isn't valid"), "{message}");
}

#[test]
fn a_page_declaring_a_negative_size_is_still_damage() {
    let message = refusal_of(&file(-1));
    assert!(message.contains("a page header is damaged"), "{message}");
}

#[test]
fn a_brotli_page_declaring_more_than_brotli_can_produce_is_refused_as_damage() {
    let message = refusal_of(&file(ZERO_MIB.len() as i32 * (1 << 21) + 1));
    assert!(message.contains("a page header is damaged"), "{message}");
}
