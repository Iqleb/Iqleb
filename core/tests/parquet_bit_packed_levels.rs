use crate::common::parquet_footer::{csv_of, encoded, refusal_of, Thrift};

use Thrift::{Binary, List, Struct, I32, I64};

const BIT_PACKED: i32 = 4;
const RLE: i32 = 3;

fn msb_packed(levels: &[u8], width: u32) -> Vec<u8> {
    let bits: Vec<u8> = levels
        .iter()
        .flat_map(|level| (0..width).rev().map(move |bit| (level >> bit) & 1))
        .collect();
    bits.chunks(8)
        .map(|chunk| {
            (0..8).fold(0u8, |byte, i| {
                (byte << 1) | chunk.get(i).copied().unwrap_or(0)
            })
        })
        .collect()
}

fn rle_runs(runs: &[(u8, usize)]) -> Vec<u8> {
    let mut run: Vec<u8> = runs
        .iter()
        .flat_map(|&(level, count)| [(count << 1) as u8, level])
        .collect();
    let mut framed = (run.len() as u32).to_le_bytes().to_vec();
    framed.append(&mut run);
    framed
}

fn page(levels: Vec<u8>, encodings: [i32; 2], entries: i32, values: &[i32]) -> Vec<u8> {
    let mut body = levels;
    for value in values {
        body.extend_from_slice(&value.to_le_bytes());
    }
    let size = body.len() as i32;
    let header = Struct(vec![
        (1, I32(0)),
        (2, I32(size)),
        (3, I32(size)),
        (
            5,
            Struct(vec![
                (1, I32(entries)),
                (2, I32(0)),
                (3, I32(encodings[0])),
                (4, I32(encodings[1])),
            ]),
        ),
    ]);
    let mut out = encoded(&header);
    out.extend(body);
    out
}

fn file(repetition: i32, page: Vec<u8>, rows: i64, values: i64) -> Vec<u8> {
    let schema = List(
        12,
        vec![
            Struct(vec![(4, Binary(b"schema".to_vec())), (5, I32(1))]),
            Struct(vec![
                (1, I32(1)),
                (3, I32(repetition)),
                (4, Binary(b"r".to_vec())),
            ]),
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
                (4, I32(0)),
                (5, I64(values)),
                (6, I64(page.len() as i64)),
                (7, I64(page.len() as i64)),
                (9, I64(4)),
            ]),
        ),
    ]);
    let footer = Struct(vec![
        (1, I32(1)),
        (2, schema),
        (3, I64(rows)),
        (
            4,
            List(
                12,
                vec![Struct(vec![
                    (1, List(12, vec![chunk])),
                    (2, I64(page.len() as i64)),
                    (3, I64(rows)),
                ])],
            ),
        ),
        (6, Binary(b"parquet-mr version 1.6.0".to_vec())),
    ]);
    let footer = encoded(&footer);
    let mut out = b"PAR1".to_vec();
    out.extend(page);
    out.extend_from_slice(&footer);
    out.extend_from_slice(&(footer.len() as u32).to_le_bytes());
    out.extend_from_slice(b"PAR1");
    out
}

fn optional() -> Vec<u8> {
    let page = page(msb_packed(&[1, 0, 1, 1], 1), [BIT_PACKED; 2], 4, &[7, 8, 9]);
    file(1, page, 4, 4)
}

fn optional_rle() -> Vec<u8> {
    let page = page(rle_runs(&[(1, 3)]), [RLE; 2], 3, &[7, 8, 9]);
    file(1, page, 3, 3)
}

fn required() -> Vec<u8> {
    let page = page(Vec::new(), [BIT_PACKED; 2], 3, &[7, 8, 9]);
    file(0, page, 3, 3)
}

#[test]
fn an_optional_column_with_bit_packed_definition_levels_is_refused_naming_the_encoding() {
    let message = refusal_of(&optional());
    assert!(message.contains("BIT_PACKED"), "{message}");
}

#[test]
fn a_required_column_naming_bit_packed_levels_it_does_not_store_still_converts() {
    assert_eq!(csv_of(&required()).unwrap(), "r\n7\n8\n9\n");
}

#[test]
fn rle_levels_in_the_same_layout_still_convert() {
    assert_eq!(csv_of(&optional_rle()).unwrap(), "r\n7\n8\n9\n");
}

fn repeated(encodings: [i32; 2]) -> Vec<u8> {
    let repetition = msb_packed(&[0, 0, 1, 0, 0, 1, 1, 0], 1);
    let definition = msb_packed(&[1, 1, 1, 0, 1, 1, 1, 1], 1);
    let rle_definition = rle_runs(&[(1, 3), (0, 1), (1, 4)]);
    let levels = match encodings {
        [BIT_PACKED, BIT_PACKED] => [repetition, definition].concat(),
        [RLE, BIT_PACKED] => [repetition, rle_definition].concat(),
        _ => [
            rle_runs(&[(0, 2), (1, 1), (0, 2), (1, 2), (0, 1)]),
            definition,
        ]
        .concat(),
    };
    let page = page(levels, encodings, 8, &[10, 20, 21, 30, 31, 32, 40]);
    file(2, page, 5, 8)
}

#[test]
fn a_repeated_column_with_any_bit_packed_levels_is_refused_naming_the_encoding() {
    for encodings in [[BIT_PACKED; 2], [RLE, BIT_PACKED], [BIT_PACKED, RLE]] {
        let message = refusal_of(&repeated(encodings));
        assert!(message.contains("BIT_PACKED"), "{encodings:?}: {message}");
    }
}

#[test]
fn an_optional_column_ignores_a_bit_packed_encoding_named_for_repetition_levels_it_does_not_store()
{
    let page = page(rle_runs(&[(1, 3)]), [RLE, BIT_PACKED], 3, &[7, 8, 9]);
    let bytes = file(1, page, 3, 3);
    assert_eq!(csv_of(&bytes).unwrap(), "r\n7\n8\n9\n");
}
