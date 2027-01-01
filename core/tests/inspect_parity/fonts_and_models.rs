use super::support::{converted_file, file};
use std::path::Path;

use iqleb_core::font::FontInspection;
use iqleb_core::{inspect, InputFormat, ModelInspection, OutputFormat};

fn name_table(records: &[(u16, &str)]) -> Vec<u8> {
    let mut table = Vec::new();
    let mut strings: Vec<u8> = Vec::new();
    for value in [0, records.len() as u16, 6 + 12 * records.len() as u16] {
        table.extend(value.to_be_bytes());
    }
    for (id, text) in records {
        let encoded: Vec<u8> = text.encode_utf16().flat_map(u16::to_be_bytes).collect();
        for value in [3, 1, 0x409, *id, encoded.len() as u16, strings.len() as u16] {
            table.extend(value.to_be_bytes());
        }
        strings.extend(encoded);
    }
    table.extend(strings);
    table
}

fn triangle() -> Vec<u8> {
    let mut glyph = Vec::new();
    for value in [1i16, 0, 0, 1, 1, 2, 0] {
        glyph.extend(value.to_be_bytes());
    }
    glyph.extend([1, 1, 1]);
    for value in [0i16, 1, 0, 0, 0, 1] {
        glyph.extend(value.to_be_bytes());
    }
    glyph.resize(32, 0);
    glyph
}

fn sfnt(flavor: u32, glyphs: u16, outline: &[u8]) -> Vec<u8> {
    let mut head = vec![0u8; 54];
    head[..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
    head[12..16].copy_from_slice(&0x5F0F_3CF5u32.to_be_bytes());
    head[18..20].copy_from_slice(&1000u16.to_be_bytes());
    let mut hhea = vec![0u8; 36];
    hhea[..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
    hhea[34..36].copy_from_slice(&glyphs.to_be_bytes());
    let hmtx = vec![0u8; 4 * usize::from(glyphs)];
    let mut maxp = vec![0u8; 32];
    maxp[4..6].copy_from_slice(&glyphs.to_be_bytes());
    let names = name_table(&[(1, "Parity Sans"), (2, "Bold")]);
    let outlines: Vec<(&[u8; 4], Vec<u8>)> = if flavor == 0x4F54_544F {
        maxp.truncate(6);
        maxp[..4].copy_from_slice(&0x0000_5000u32.to_be_bytes());
        vec![(b"CFF ", vec![1, 0, 4, 1, 0, 0, 0, 0])]
    } else {
        maxp[..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
        let end = (outline.len() / 2) as u16;
        let mut loca = vec![0u8; 2];
        loca.extend(end.to_be_bytes().repeat(usize::from(glyphs)));
        vec![(b"glyf", outline.to_vec()), (b"loca", loca)]
    };
    let mut tables = outlines;
    tables.extend([
        (b"head", head),
        (b"hhea", hhea),
        (b"hmtx", hmtx),
        (b"maxp", maxp),
        (b"name", names),
    ]);
    tables.sort_by_key(|(tag, _)| **tag);
    let mut bytes = flavor.to_be_bytes().to_vec();
    for value in [tables.len() as u16, 0, 0, 0] {
        bytes.extend(value.to_be_bytes());
    }
    let mut offset = 12 + 16 * tables.len();
    for (tag, data) in &tables {
        bytes.extend(*tag);
        for value in [0, offset as u32, data.len() as u32] {
            bytes.extend(value.to_be_bytes());
        }
        offset += data.len().next_multiple_of(4);
    }
    for (_, data) in &tables {
        bytes.extend(data);
        bytes.resize(bytes.len().next_multiple_of(4), 0);
    }
    bytes
}

fn glyphs_in_maxp(path: &Path) -> u32 {
    let bytes = std::fs::read(path).expect("read font");
    let word = |at: usize| u16::from_be_bytes([bytes[at], bytes[at + 1]]);
    let record = (0..usize::from(word(4)))
        .map(|index| 12 + 16 * index)
        .find(|&at| &bytes[at..at + 4] == b"maxp")
        .expect("maxp");
    let offset = u32::from_be_bytes(bytes[record + 8..record + 12].try_into().expect("offset"));
    u32::from(word(offset as usize + 4))
}

fn font(input: &Path) -> (InputFormat, FontInspection) {
    let info = inspect(input, None).expect("inspect");
    (info.format, info.font.expect("font"))
}

fn assert_same_face(written: &FontInspection, source: &FontInspection) {
    assert_eq!(written.glyph_count, source.glyph_count);
    assert_eq!(written.outlines, source.outlines);
    assert_eq!(written.variable, source.variable);
    assert_eq!(written.family, source.family);
    assert_eq!(written.style, source.style);
    let tags = |font: &FontInspection| {
        let mut tags: Vec<_> = font.tables.iter().map(|table| table.tag.clone()).collect();
        tags.sort();
        tags
    };
    assert_eq!(tags(written), tags(source));
}

fn check_font(name: &str, flavor: u32, format: InputFormat, plain: OutputFormat) {
    let (_dir, input) = file(name, &sfnt(flavor, 7, &triangle()));
    let (detected, source) = font(&input);
    assert_eq!(detected, format);
    assert_eq!(source.glyph_count, Some(7));
    assert_eq!(source.family.as_deref(), Some("Parity Sans"));
    assert_eq!(source.style.as_deref(), Some("Bold"));
    for (to, wrapped, others) in [
        (OutputFormat::Woff, InputFormat::Woff, OutputFormat::Woff2),
        (OutputFormat::Woff2, InputFormat::Woff2, OutputFormat::Woff),
    ] {
        let (_wrapped_dir, wrapper) = converted_file(&input, to);
        let (detected, reported) = font(&wrapper);
        assert_eq!(detected, wrapped);
        assert_same_face(&reported, &source);
        let (_plain_dir, unwrapped) = converted_file(&wrapper, plain);
        assert_eq!(Some(glyphs_in_maxp(&unwrapped)), reported.glyph_count);
        assert_same_face(&font(&unwrapped).1, &reported);
        let (_other_dir, other) = converted_file(&wrapper, others);
        assert_same_face(&font(&other).1, &reported);
    }
}

#[test]
fn truetype_face_through_every_wrapper() {
    check_font("a.ttf", 0x0001_0000, InputFormat::Ttf, OutputFormat::Ttf);
}

#[test]
fn cff_face_through_every_wrapper() {
    check_font("a.otf", 0x4F54_544F, InputFormat::Otf, OutputFormat::Otf);
}

#[test]
fn a_woff_of_blank_glyphs_can_be_read_back() {
    let (_dir, input) = file("a.ttf", &sfnt(0x0001_0000, 7, &[]));
    let (_wrapped_dir, wrapper) = converted_file(&input, OutputFormat::Woff);
    assert_same_face(&font(&wrapper).1, &font(&input).1);
    let (_unwrapped_dir, unwrapped) = converted_file(&wrapper, OutputFormat::Ttf);
    assert_same_face(&font(&unwrapped).1, &font(&input).1);
}

#[derive(Debug, PartialEq, Eq)]
struct Counts {
    vertices: usize,
    triangles: usize,
}

fn lines_starting(text: &str, start: &str) -> usize {
    text.lines().filter(|line| line.starts_with(start)).count()
}

fn declared(header: &str, element: &str) -> usize {
    let prefix = format!("element {element} ");
    header
        .lines()
        .find_map(|line| line.strip_prefix(&prefix))
        .expect("element")
        .trim()
        .parse()
        .expect("count")
}

fn written_counts(path: &Path, to: OutputFormat) -> Counts {
    let bytes = std::fs::read(path).expect("read model");
    let text = String::from_utf8_lossy(&bytes);
    match to {
        OutputFormat::Obj => Counts {
            vertices: lines_starting(&text, "v "),
            triangles: lines_starting(&text, "f "),
        },
        OutputFormat::Ply => Counts {
            vertices: declared(&text, "vertex"),
            triangles: declared(&text, "face"),
        },
        _ => {
            let triangles =
                u32::from_le_bytes(bytes[80..84].try_into().expect("triangle count")) as usize;
            assert_eq!(bytes.len(), 84 + 50 * triangles);
            Counts {
                vertices: 3 * triangles,
                triangles,
            }
        }
    }
}

fn model(input: &Path) -> (InputFormat, ModelInspection) {
    let info = inspect(input, None).expect("inspect");
    (info.format, info.model.expect("model"))
}

fn check_model(name: &str, bytes: &[u8], format: InputFormat, expected: Counts) {
    let (_dir, input) = file(name, bytes);
    let (detected, source) = model(&input);
    assert_eq!(detected, format);
    assert_eq!(
        (source.vertices, source.triangles),
        (expected.vertices as u64, expected.triangles as u64)
    );
    for to in [OutputFormat::Stl, OutputFormat::Obj, OutputFormat::Ply] {
        if to.extension() == input.extension().expect("extension") {
            continue;
        }
        let (_out, output) = converted_file(&input, to);
        let written = written_counts(&output, to);
        assert_eq!(written.triangles as u64, source.triangles, "{to:?}");
        let (_, reported) = model(&output);
        assert_eq!(reported.triangles, source.triangles, "{to:?}");
        if to != OutputFormat::Stl {
            assert_eq!(written.vertices as u64, source.vertices, "{to:?}");
            assert_eq!(reported.vertices, source.vertices, "{to:?}");
        }
    }
}

fn counts(vertices: usize, triangles: usize) -> Counts {
    Counts {
        vertices,
        triangles,
    }
}

const ASCII_STL: &str = "solid s\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\nendloop\nendfacet\nfacet normal 0 0 1\nouter loop\nvertex 1 0 0\nvertex 1 1 0\nvertex 0 1 0\nendloop\nendfacet\nendsolid s\n";

fn binary_stl() -> Vec<u8> {
    let mut bytes = vec![0u8; 80];
    bytes.extend(2u32.to_le_bytes());
    for triangle in [
        [[0f32, 0., 0.], [1., 0., 0.], [0., 1., 0.]],
        [[1., 0., 0.], [1., 1., 0.], [0., 1., 0.]],
    ] {
        for value in [0f32, 0., 1.]
            .into_iter()
            .chain(triangle.into_iter().flatten())
        {
            bytes.extend(value.to_le_bytes());
        }
        bytes.extend([0, 0]);
    }
    bytes
}

#[test]
fn stl_triangles_in_both_spellings() {
    for bytes in [ASCII_STL.as_bytes().to_vec(), binary_stl()] {
        let (_dir, input) = file("a.stl", &bytes);
        let vertices = model(&input).1.vertices as usize;
        assert!(vertices == 4 || vertices == 6, "{vertices}");
        check_model("a.stl", &bytes, InputFormat::Stl, counts(vertices, 2));
    }
}

#[test]
fn obj_polygons_report_the_triangles_they_become() {
    let text = b"o box\ng side\nv 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\nv 2 0 0\nf 1 2 3 4\nf 2 5 3\n";
    let (_dir, input) = file("a.obj", text);
    let source = model(&input).1;
    assert_eq!(
        (source.objects, source.groups, source.polygons_triangulated),
        (1, 1, 1)
    );
    check_model("a.obj", text, InputFormat::Obj, counts(5, 3));
}

#[test]
fn ply_faces_and_vertices() {
    check_model(
        "a.ply",
        b"ply\nformat ascii 1.0\nelement vertex 4\nproperty float x\nproperty float y\nproperty float z\nelement face 1\nproperty list uchar int vertex_indices\nend_header\n0 0 0\n1 0 0\n1 1 0\n0 1 0\n4 0 1 2 3\n",
        InputFormat::Ply,
        counts(4, 2),
    );
}
