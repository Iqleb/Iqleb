use iqleb_core::OutputFormat;

use crate::common::edge_cases::{refused, run};

const ASCII: &str = "solid t\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\nendloop\nendfacet\nendsolid t\n";

fn binary(declared: u32, triangles: usize) -> Vec<u8> {
    let mut out = vec![0u8; 80];
    out.extend_from_slice(&declared.to_le_bytes());
    for _ in 0..triangles {
        for value in [
            0.0f32, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0,
        ] {
            out.extend_from_slice(&value.to_le_bytes());
        }
        out.extend_from_slice(&[0, 0]);
    }
    out
}

fn assert_refused(bytes: &[u8]) {
    let (inspected, converted) = refused("case.stl", bytes, OutputFormat::Obj);
    assert_eq!(
        inspected.kind(),
        converted.kind(),
        "{}",
        bytes.escape_ascii()
    );
}

fn assert_reads(bytes: &[u8]) {
    let outcome = run("case.stl", bytes, OutputFormat::Obj);
    outcome.inspected.unwrap();
    outcome.converted.unwrap();
    assert!(!outcome.output.is_empty());
}

#[test]
fn a_whole_triangle_reads_in_both_encodings() {
    assert_reads(&binary(1, 1));
    assert_reads(ASCII.as_bytes());
}

#[test]
fn every_truncation_of_a_binary_file_is_refused() {
    let whole = binary(2, 2);
    for length in 0..whole.len() {
        assert_refused(&whole[..length]);
    }
}

#[test]
fn every_truncation_of_an_ascii_file_before_endsolid_is_refused() {
    let end = ASCII.find("endsolid").unwrap() + "endsolid".len();
    for length in 0..end {
        assert_refused(&ASCII.as_bytes()[..length]);
    }
}

#[test]
fn declared_triangle_counts_that_disagree_with_the_length_are_refused() {
    for (declared, triangles) in [
        (1, 0),
        (0, 1),
        (2, 1),
        (1, 2),
        (u32::MAX, 0),
        (u32::MAX, 1),
        (i32::MAX as u32, 1),
    ] {
        assert_refused(&binary(declared, triangles));
    }
}

#[test]
fn non_finite_coordinates_are_refused_in_both_encodings() {
    for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        for at in [84, 84 + 12, 84 + 44] {
            let mut bytes = binary(1, 1);
            bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
            assert_refused(&bytes);
        }
    }
    for token in ["nan", "inf", "-inf", "1e999", "x"] {
        assert_refused(
            ASCII
                .replace("vertex 1 0 0", &format!("vertex {token} 0 0"))
                .as_bytes(),
        );
    }
}

#[test]
fn foreign_and_garbage_content_is_refused() {
    let hostile: [&[u8]; 5] = [
        b"x",
        b"solid",
        b"PK\x03\x04\x14\x00\x00\x00",
        b"ply\nformat ascii 1.0\nend_header\n",
        &[0xA5; 200],
    ];
    for bytes in hostile {
        assert_refused(bytes);
    }
}

#[test]
fn text_traps_in_ascii_files_are_read_or_refused_cleanly() {
    for ending in ["\r\n", "\n"] {
        assert_reads(ASCII.replace('\n', ending).as_bytes());
    }
    let mut marked = vec![0xEF, 0xBB, 0xBF];
    marked.extend_from_slice(ASCII.as_bytes());
    assert_reads(&marked);
    assert_refused(ASCII.replace('\n', "\r").as_bytes());
    let mut wide = vec![0xFF, 0xFE];
    wide.extend(ASCII.encode_utf16().flat_map(u16::to_le_bytes));
    assert_refused(&wide);
    let mut broken = ASCII.as_bytes().to_vec();
    broken[ASCII.find("outer").unwrap()] = 0xFF;
    assert_refused(&broken);
    assert_refused(ASCII.replace("outer", "ou\0ter").as_bytes());
    assert_refused(ASCII.replace("outer", &"o".repeat(1 << 17)).as_bytes());
}

#[test]
fn nested_and_repeated_solids_are_refused() {
    assert_refused(ASCII.repeat(2).as_bytes());
    assert_refused(format!("solid a\n{}", "solid b\n".repeat(64)).as_bytes());
    assert_refused(
        ASCII
            .replace("outer loop", "facet normal 0 0 1\nouter loop")
            .as_bytes(),
    );
}
