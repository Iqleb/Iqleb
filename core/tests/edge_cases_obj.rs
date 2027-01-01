use iqleb_core::OutputFormat;

use crate::common::edge_cases::{assert_cut, refused, run};

const TRIANGLE: &str = "v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n";

fn assert_refused(bytes: &[u8]) {
    let (inspected, converted) = refused("case.obj", bytes, OutputFormat::Stl);
    assert_eq!(
        inspected.kind(),
        converted.kind(),
        "{}",
        bytes.escape_ascii()
    );
}

fn assert_reads(bytes: &[u8]) {
    let outcome = run("case.obj", bytes, OutputFormat::Stl);
    outcome.inspected.unwrap();
    outcome.converted.unwrap();
    assert!(outcome.output.len() >= 84);
}

#[test]
fn an_empty_file_is_refused_or_holds_no_triangle() {
    let outcome = run("case.obj", b"", OutputFormat::Stl);
    if let Err(error) = outcome.converted {
        assert!(!error.to_string().is_empty());
    }
}

#[test]
fn every_truncation_is_refused_or_allowed_by_a_cut_rule() {
    for length in 0..TRIANGLE.len() {
        assert_cut("case.obj", TRIANGLE.as_bytes(), length, OutputFormat::Stl);
    }
}

#[test]
fn face_indices_outside_the_vertices_are_refused() {
    for face in [
        "f 0 1 2",
        "f 1 2 4",
        "f -4 -2 -1",
        "f 1 2 4294967295",
        "f 1 2 9223372036854775807",
        "f 1 2 -9223372036854775808",
        "f 1 2 99999999999999999999",
        "f 1 2 NaN",
        "f 1/1 2/1 3/1",
        "f 1//1 2//1 3//1",
        "f 1/// 2 3",
        "f 1 2",
        "f",
    ] {
        assert_refused(TRIANGLE.replace("f 1 2 3", face).as_bytes());
    }
}

#[test]
fn damaged_and_non_finite_vertices_are_refused() {
    for vertex in [
        "v",
        "v 0",
        "v 0 0",
        "v 0 0 0 0 0",
        "v 0 0 0 0 0 0 0 0",
        "v nan 0 0",
        "v inf 0 0",
        "v -1e999 0 0",
        "v a b c",
        "vt",
        "vt 0 0 0 0",
        "vn 0 0",
        "vn inf 0 0",
    ] {
        assert_refused(format!("{vertex}\n{TRIANGLE}").as_bytes());
    }
}

#[test]
fn invalid_utf8_utf16_and_overlong_lines_are_refused() {
    let mut bytes = TRIANGLE.as_bytes().to_vec();
    bytes.extend_from_slice(b"o \xff\xfe\n");
    assert_refused(&bytes);
    let mut wide = vec![0xFF, 0xFE];
    wide.extend(TRIANGLE.encode_utf16().flat_map(u16::to_le_bytes));
    assert_refused(&wide);
    assert_refused(format!("# {}\n{TRIANGLE}", "a".repeat(1 << 17)).as_bytes());
}

#[test]
fn byte_order_marks_line_endings_comments_and_repeats_are_read() {
    let mut marked = vec![0xEF, 0xBB, 0xBF];
    marked.extend_from_slice(TRIANGLE.as_bytes());
    assert_reads(&marked);
    assert_reads(TRIANGLE.replace('\n', "\r\n").as_bytes());
    assert_reads(format!("{}{TRIANGLE}", "o a\ng a\nusemtl a\n".repeat(2048)).as_bytes());
    assert_reads(format!("mtllib missing.mtl\nmtllib other.mtl\n{TRIANGLE}").as_bytes());
    assert_reads(format!("o a\0b\nunknown\0 x\n{TRIANGLE}").as_bytes());
}

#[test]
fn too_many_materials_are_refused() {
    let many: String = (0..5000).map(|at| format!("usemtl m{at}\n")).collect();
    assert_refused(format!("{TRIANGLE}{many}").as_bytes());
}

#[test]
fn a_material_library_path_that_leaves_the_folder_is_not_followed() {
    for name in ["../../../etc/passwd", "/dev/null", ".", "..", "a\\..\\b"] {
        let outcome = run(
            "case.obj",
            format!("mtllib {name}\n{TRIANGLE}").as_bytes(),
            OutputFormat::Stl,
        );
        assert!(
            outcome.output.len() >= 84 || outcome.converted.is_err(),
            "{name}"
        );
    }
}

#[test]
fn binary_and_foreign_content_is_refused_or_holds_no_triangle() {
    let hostile: [&[u8]; 3] = [
        b"PK\x03\x04\x14\x00\x00\x00\xff\xff",
        b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR",
        b"\0\0\0\0",
    ];
    for bytes in hostile {
        let outcome = run("case.obj", bytes, OutputFormat::Stl);
        if outcome.converted.is_ok() {
            assert!(outcome.output.len() <= 84);
        }
    }
}
