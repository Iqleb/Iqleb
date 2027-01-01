use iqleb_core::OutputFormat;

use crate::common::edge_cases::{refused, run};

const ASCII: &str = "ply\nformat ascii 1.0\nelement vertex 3\nproperty float x\nproperty float y\nproperty float z\nelement face 1\nproperty list uchar int vertex_indices\nend_header\n0 0 0\n1 0 0\n0 1 0\n3 0 1 2\n";

fn header(encoding: &str, vertices: &str, faces: &str) -> Vec<u8> {
    format!(
        "ply\nformat {encoding} 1.0\nelement vertex {vertices}\nproperty float x\nproperty float y\nproperty float z\nelement face {faces}\nproperty list uchar int vertex_indices\nend_header\n"
    )
    .into_bytes()
}

fn binary(corners: u8, indices: [i32; 3], first: f32) -> Vec<u8> {
    let mut out = header("binary_little_endian", "3", "1");
    for value in [first, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0] {
        out.extend_from_slice(&value.to_le_bytes());
    }
    out.push(corners);
    for index in indices {
        out.extend_from_slice(&index.to_le_bytes());
    }
    out
}

fn assert_refused(bytes: &[u8]) {
    let (inspected, converted) = refused("case.ply", bytes, OutputFormat::Stl);
    assert_eq!(
        inspected.kind(),
        converted.kind(),
        "{}",
        bytes.escape_ascii()
    );
}

fn assert_reads(bytes: &[u8]) {
    let outcome = run("case.ply", bytes, OutputFormat::Stl);
    outcome.inspected.unwrap();
    outcome.converted.unwrap();
    assert!(outcome.output.len() >= 84);
}

#[test]
fn a_whole_triangle_reads_in_ascii_and_binary() {
    assert_reads(ASCII.as_bytes());
    assert_reads(&binary(3, [0, 1, 2], 0.0));
}

#[test]
fn every_truncation_of_a_binary_file_is_refused() {
    let whole = binary(3, [0, 1, 2], 0.0);
    for length in 0..whole.len() {
        assert_refused(&whole[..length]);
    }
}

#[test]
fn every_truncation_of_an_ascii_file_before_its_last_value_is_refused() {
    for length in 0..ASCII.len() - 2 {
        assert_refused(&ASCII.as_bytes()[..length]);
    }
}

#[test]
fn wrong_magic_and_damaged_headers_are_refused() {
    for text in [
        "PLY\n",
        "plyx\n",
        "ply",
        "ply\nend_header\n",
        "ply\nformat ascii 2.0\nend_header\n",
        "ply\nformat ebcdic 1.0\nend_header\n",
        "ply\nformat ascii 1.0\nend_header\n",
        "ply\nformat ascii 1.0\nelement vertex 1\nend_header\n0\n",
    ] {
        assert_refused(text.as_bytes());
    }
}

#[test]
fn declared_counts_beyond_the_data_are_refused() {
    for count in [
        "4294967295",
        "9223372036854775807",
        "18446744073709551615",
        "18446744073709551616",
        "-1",
        "NaN",
    ] {
        assert_refused(&header("ascii", count, "0"));
        assert_refused(&header("binary_little_endian", "0", count));
    }
}

#[test]
fn face_lists_with_impossible_lengths_or_indices_are_refused() {
    for bytes in [
        binary(255, [0, 1, 2], 0.0),
        binary(4, [0, 1, 2], 0.0),
        binary(3, [0, 1, 3], 0.0),
        binary(3, [0, 1, -1], 0.0),
        binary(3, [0, 1, i32::MAX], 0.0),
    ] {
        assert_refused(&bytes);
    }
    for face in [
        "4294967295 0 1 2",
        "-3 0 1 2",
        "2.5 0 1 2",
        "NaN 0 1 2",
        "3 0 1 1.5",
    ] {
        assert_refused(ASCII.replace("3 0 1 2", face).as_bytes());
    }
}

#[test]
fn non_finite_coordinates_are_refused() {
    for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert_refused(&binary(3, [0, 1, 2], value));
    }
    for token in ["nan", "inf", "1e999", "x"] {
        assert_refused(ASCII.replace("1 0 0", &format!("{token} 0 0")).as_bytes());
    }
}

#[test]
fn text_traps_are_read_or_refused_cleanly() {
    assert_reads(ASCII.replace('\n', "\r\n").as_bytes());
    assert_refused(ASCII.replace('\n', "\r").as_bytes());
    let mut marked = vec![0xEF, 0xBB, 0xBF];
    marked.extend_from_slice(ASCII.as_bytes());
    assert_refused(&marked);
    assert_refused(ASCII.replace("0 1 0", "0 1\0 0").as_bytes());
    let mut broken = ASCII.as_bytes().to_vec();
    broken[ASCII.find("end_header").unwrap() + 12] = 0xFF;
    assert_refused(&broken);
    let long = format!("comment {}\nend_header", "a".repeat(1 << 17));
    assert_refused(ASCII.replace("end_header", &long).as_bytes());
}

#[test]
fn oversized_header_sections_are_refused() {
    let comments = format!("{}end_header", "comment\n".repeat(70_000));
    assert_refused(ASCII.replace("end_header", &comments).as_bytes());
    let elements = format!("{}end_header", "element e 0\nproperty float x\n".repeat(64));
    assert_refused(ASCII.replace("end_header", &elements).as_bytes());
    let properties = format!("{}element face 1", "property float p\n".repeat(64));
    assert_refused(ASCII.replace("element face 1", &properties).as_bytes());
}

#[test]
fn repeated_elements_are_skipped_without_replacing_the_first() {
    let again = "element vertex 1\nproperty float x\nend_header";
    let text = format!("{}7\n", ASCII.replace("end_header", again));
    assert_reads(text.as_bytes());
}
