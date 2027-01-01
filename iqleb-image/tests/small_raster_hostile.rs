use std::path::Path;

use iqleb_image::{
    decode_from_memory, decode_from_path, read_header_from_path, ColorType, ImageAxis, ImageError,
    ImageMemoryDetail, MAX_IMAGE_DIMENSION,
};

fn write(dir: &Path, name: &str, bytes: &[u8]) -> std::path::PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, bytes).unwrap();
    path
}

fn qoi_header(width: u32, height: u32, channels: u8, space: u8) -> Vec<u8> {
    let mut head = b"qoif".to_vec();
    head.extend_from_slice(&width.to_be_bytes());
    head.extend_from_slice(&height.to_be_bytes());
    head.extend_from_slice(&[channels, space]);
    head
}

fn tga_header(
    kind: u8,
    map: (u8, u16, u8),
    size: (u16, u16),
    depth: u8,
    descriptor: u8,
) -> Vec<u8> {
    let mut head = vec![0, map.0, kind];
    head.extend_from_slice(&0u16.to_le_bytes());
    head.extend_from_slice(&map.1.to_le_bytes());
    head.push(map.2);
    head.extend_from_slice(&[0, 0, 0, 0]);
    head.extend_from_slice(&size.0.to_le_bytes());
    head.extend_from_slice(&size.1.to_le_bytes());
    head.extend_from_slice(&[depth, descriptor]);
    head
}

fn rgba(path: &Path) -> (u32, u32, Vec<u8>) {
    decode_from_path(path).unwrap().to_rgba8()
}

#[test]
fn qoi_reads_both_recorded_colour_spaces_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    for space in [0, 1] {
        let mut bytes = qoi_header(2, 1, 3, space);
        bytes.extend_from_slice(&[0xfe, 1, 2, 3, 0xfe, 4, 5, 6]);
        bytes.extend_from_slice(&[0, 0, 0, 0, 0, 0, 0, 1]);
        let path = write(dir.path(), "space.qoi", &bytes);
        assert_eq!(rgba(&path).2, [1, 2, 3, 255, 4, 5, 6, 255]);
    }
}

#[test]
fn qoi_header_fields_outside_the_specification_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    for (name, bytes) in [
        ("channels.qoi", qoi_header(1, 1, 5, 0)),
        ("space.qoi", qoi_header(1, 1, 3, 2)),
        ("magic.qoi", b"qoig\0\0\0\x01\0\0\0\x01\x03\0".to_vec()),
        ("short.qoi", b"qoif\0\0".to_vec()),
    ] {
        let path = write(dir.path(), name, &bytes);
        assert!(
            matches!(
                decode_from_path(&path),
                Err(ImageError::InvalidImage { .. })
            ),
            "{name}"
        );
    }
}

#[test]
fn qoi_declaring_a_huge_size_is_refused_before_any_allocation() {
    let dir = tempfile::tempdir().unwrap();
    let wide = write(dir.path(), "wide.qoi", &qoi_header(u32::MAX, 1, 4, 0));
    for refused in [
        decode_from_path(&wide).unwrap_err(),
        read_header_from_path(&wide).unwrap_err(),
    ] {
        assert!(matches!(
            refused,
            ImageError::AxisTooLarge {
                axis: ImageAxis::Wide,
                size: u32::MAX,
                ..
            }
        ));
    }
    let area = write(
        dir.path(),
        "area.qoi",
        &qoi_header(MAX_IMAGE_DIMENSION, MAX_IMAGE_DIMENSION, 4, 0),
    );
    assert!(matches!(
        decode_from_path(&area),
        Err(ImageError::NeedsMemory {
            detail: ImageMemoryDetail::HeaderTooBig { .. },
            ..
        })
    ));
    assert!(matches!(
        decode_from_memory(&qoi_header(MAX_IMAGE_DIMENSION, MAX_IMAGE_DIMENSION, 4, 0)),
        Err(ImageError::NeedsMemory { .. })
    ));
}

#[test]
fn qoi_with_an_empty_axis_or_cut_data_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let empty = write(dir.path(), "empty.qoi", &qoi_header(0, 4, 3, 0));
    assert!(matches!(
        decode_from_path(&empty),
        Err(ImageError::EmptyAxis {
            width: 0,
            height: 4,
            ..
        })
    ));
    let mut cut = qoi_header(4, 4, 3, 0);
    cut.extend_from_slice(&[0xfe, 1, 2, 3, 0xfe, 4]);
    let path = write(dir.path(), "cut.qoi", &cut);
    let Err(ImageError::InvalidImage { source, .. }) = decode_from_path(&path) else {
        panic!("a cut QOI is not refused as invalid data");
    };
    assert!(iqleb_image::decode_failure_text(&source).contains("truncated"));
    assert!(decode_from_memory(&cut).is_err());
}

#[test]
fn qoi_run_longer_than_the_image_stops_at_the_last_pixel() {
    let mut bytes = qoi_header(2, 1, 4, 0);
    bytes.push(0xc0 | 61);
    let back = decode_from_memory(&bytes).unwrap();
    assert_eq!(back.to_rgba8().2, [0, 0, 0, 255, 0, 0, 0, 255]);
}

#[test]
fn tga_reads_every_pixel_layout_and_both_origins() {
    let dir = tempfile::tempdir().unwrap();
    let mut bottom_up = tga_header(2, (0, 0, 0), (2, 2), 24, 0);
    bottom_up.extend_from_slice(&[3, 2, 1, 6, 5, 4, 9, 8, 7, 12, 11, 10]);
    let (_, _, pixels) = rgba(&write(dir.path(), "bottom.tga", &bottom_up));
    assert_eq!(
        pixels,
        [7, 8, 9, 255, 10, 11, 12, 255, 1, 2, 3, 255, 4, 5, 6, 255]
    );
    let mut top_down = tga_header(2, (0, 0, 0), (2, 2), 24, 0x20);
    top_down.extend_from_slice(&[3, 2, 1, 6, 5, 4, 9, 8, 7, 12, 11, 10]);
    let (_, _, pixels) = rgba(&write(dir.path(), "top.tga", &top_down));
    assert_eq!(
        pixels,
        [1, 2, 3, 255, 4, 5, 6, 255, 7, 8, 9, 255, 10, 11, 12, 255]
    );
    let mut alpha = tga_header(2, (0, 0, 0), (1, 1), 32, 0x28);
    alpha.extend_from_slice(&[3, 2, 1, 77]);
    let held = decode_from_path(&write(dir.path(), "alpha.tga", &alpha)).unwrap();
    assert_eq!(held.color_type(), ColorType::Rgba8);
    assert_eq!(held.to_rgba8().2, [1, 2, 3, 77]);
    let mut grey = tga_header(3, (0, 0, 0), (2, 1), 8, 0x20);
    grey.extend_from_slice(&[40, 200]);
    let held = decode_from_path(&write(dir.path(), "grey.tga", &grey)).unwrap();
    assert_eq!(held.color_type(), ColorType::L8);
}

#[test]
fn tga_reads_run_length_and_colour_mapped_images() {
    let dir = tempfile::tempdir().unwrap();
    let mut runs = tga_header(10, (0, 0, 0), (4, 1), 24, 0x20);
    runs.extend_from_slice(&[0x82, 3, 2, 1, 0x00, 9, 8, 7]);
    let (_, _, pixels) = rgba(&write(dir.path(), "runs.tga", &runs));
    assert_eq!(
        pixels,
        [1, 2, 3, 255, 1, 2, 3, 255, 1, 2, 3, 255, 7, 8, 9, 255]
    );
    let mut mapped = tga_header(1, (1, 2, 24), (3, 1), 8, 0x20);
    mapped.extend_from_slice(&[3, 2, 1, 6, 5, 4]);
    mapped.extend_from_slice(&[1, 0, 1]);
    let (_, _, pixels) = rgba(&write(dir.path(), "mapped.tga", &mapped));
    assert_eq!(pixels, [4, 5, 6, 255, 1, 2, 3, 255, 4, 5, 6, 255]);
}

#[test]
fn tga_bad_run_length_packets_and_huge_sizes_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let mut overrun = tga_header(10, (0, 0, 0), (2, 2), 24, 0x20);
    overrun.extend_from_slice(&[0xff, 1, 2, 3]);
    let path = write(dir.path(), "overrun.tga", &overrun);
    assert_eq!(rgba(&path).2, [3, 2, 1, 255].repeat(4));
    let mut cut = tga_header(10, (0, 0, 0), (2, 2), 24, 0x20);
    cut.extend_from_slice(&[0x03, 1, 2, 3]);
    let path = write(dir.path(), "cut.tga", &cut);
    assert!(decode_from_path(&path).is_err());
    let huge = tga_header(2, (0, 0, 0), (u16::MAX, u16::MAX), 32, 0);
    let path = write(dir.path(), "huge.tga", &huge);
    assert!(matches!(
        decode_from_path(&path),
        Err(ImageError::AxisTooLarge { .. })
    ));
    let big = tga_header(2, (0, 0, 0), (30_000, 30_000), 32, 0);
    let path = write(dir.path(), "big.tga", &big);
    assert!(matches!(
        decode_from_path(&path),
        Err(ImageError::NeedsMemory { .. })
    ));
}

#[test]
fn tga_in_memory_is_recognised_by_its_footer() {
    let mut bytes = tga_header(2, (0, 0, 0), (1, 1), 24, 0x20);
    bytes.extend_from_slice(&[3, 2, 1]);
    assert!(decode_from_memory(&bytes).is_err());
    bytes.extend_from_slice(&[0; 8]);
    bytes.extend_from_slice(b"TRUEVISION-XFILE.\0");
    assert_eq!(
        decode_from_memory(&bytes).unwrap().to_rgba8().2,
        [1, 2, 3, 255]
    );
}

#[test]
fn pnm_reads_ascii_and_binary_variants_and_both_sample_depths() {
    let dir = tempfile::tempdir().unwrap();
    let cases: Vec<(&str, Vec<u8>, Vec<u8>)> = vec![
        (
            "p1.pbm",
            b"P1\n# comment\n3 1\n1 0 1\n".to_vec(),
            vec![0, 0, 0, 255, 255, 255, 255, 255, 0, 0, 0, 255],
        ),
        (
            "p2.pgm",
            b"P2\n2 1\n255\n10 20\n".to_vec(),
            vec![10, 10, 10, 255, 20, 20, 20, 255],
        ),
        (
            "p3.ppm",
            b"P3\n1 1\n255\n1 2 3\n".to_vec(),
            vec![1, 2, 3, 255],
        ),
        (
            "p4.pbm",
            [b"P4\n8 1\n".as_slice(), &[0b1010_0000]].concat(),
            [0u8, 255, 0, 255, 255, 255, 255, 255]
                .iter()
                .flat_map(|&v| [v, v, v, 255])
                .collect(),
        ),
        (
            "p5.pgm",
            [b"P5\n2 1\n255\n".as_slice(), &[10, 20]].concat(),
            vec![10, 10, 10, 255, 20, 20, 20, 255],
        ),
        (
            "p6.ppm",
            [b"P6\n1 1\n255\n".as_slice(), &[1, 2, 3]].concat(),
            vec![1, 2, 3, 255],
        ),
        (
            "p7.pam",
            [
                b"P7\nWIDTH 1\nHEIGHT 1\nDEPTH 4\nMAXVAL 255\nTUPLTYPE RGB_ALPHA\nENDHDR\n"
                    .as_slice(),
                &[1, 2, 3, 4],
            ]
            .concat(),
            vec![1, 2, 3, 4],
        ),
    ];
    for (name, bytes, expected) in cases {
        let path = write(dir.path(), name, &bytes);
        let (_, _, pixels) = rgba(&path);
        assert_eq!(pixels, expected, "{name}");
    }
    let deep = write(
        dir.path(),
        "deep.pgm",
        &[b"P5\n1 1\n65535\n".as_slice(), &[0x12, 0x34]].concat(),
    );
    let held = decode_from_path(&deep).unwrap();
    assert_eq!(held.color_type(), ColorType::L16);
}

#[test]
fn pnm_by_magic_number_is_read_whatever_pnm_extension_it_has() {
    let dir = tempfile::tempdir().unwrap();
    let grey = [b"P5\n1 1\n255\n".as_slice(), &[9]].concat();
    for name in ["a.pnm", "a.ppm", "a.pgm", "a.pam"] {
        let path = write(dir.path(), name, &grey);
        assert_eq!(rgba(&path).2, [9, 9, 9, 255], "{name}");
    }
}

#[test]
fn pnm_hostile_headers_and_cut_data_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let huge = write(dir.path(), "huge.ppm", b"P6\n99999 99999\n255\n");
    assert!(matches!(
        decode_from_path(&huge),
        Err(ImageError::AxisTooLarge { .. })
    ));
    let pam = write(
        dir.path(),
        "huge.pam",
        b"P7\nWIDTH 99999\nHEIGHT 1\nDEPTH 3\nMAXVAL 255\nTUPLTYPE RGB\nENDHDR\n",
    );
    assert!(matches!(
        decode_from_path(&pam),
        Err(ImageError::AxisTooLarge { .. })
    ));
    let area = write(dir.path(), "area.ppm", b"P6\n30000 30000\n255\n");
    assert!(matches!(
        decode_from_path(&area),
        Err(ImageError::NeedsMemory { .. })
    ));
    let cut = write(dir.path(), "cut.ppm", b"P6\n4 4\n255\n\x01\x02\x03");
    assert!(decode_from_path(&cut).is_err());
    let text_cut = write(dir.path(), "cut.pgm", b"P2\n4 4\n255\n1 2 3\n");
    assert!(decode_from_path(&text_cut).is_err());
}

fn sparse(dir: &Path, name: &str, head: &[u8], length: u64) -> std::path::PathBuf {
    let path = dir.join(name);
    let mut file = std::fs::File::create(&path).unwrap();
    std::io::Write::write_all(&mut file, head).unwrap();
    file.set_len(length).unwrap();
    path
}

fn text_limit_refused(path: &Path) -> bool {
    matches!(
        decode_from_path(path),
        Err(ImageError::NeedsMemory { detail: ImageMemoryDetail::DecoderLimits { message, .. }, .. })
            if message.contains("text limit")
    )
}

#[test]
fn pnm_ascii_text_is_refused_one_byte_above_the_ceiling_and_not_at_it() {
    let dir = tempfile::tempdir().unwrap();
    let limit = iqleb_image::guard::MAX_PNM_TEXT_BYTES;
    for magic in ["P1", "P2", "P3"] {
        let head = format!("{magic}\n2 2\n255\n");
        let over = sparse(dir.path(), "over.pnm", head.as_bytes(), limit + 1);
        assert!(text_limit_refused(&over), "{magic} above the ceiling");
        let at = sparse(dir.path(), "at.pnm", head.as_bytes(), limit);
        assert!(!text_limit_refused(&at), "{magic} at the ceiling");
    }
}

#[test]
fn pnm_binary_variants_and_short_files_are_not_held_to_the_text_ceiling() {
    let dir = tempfile::tempdir().unwrap();
    let limit = iqleb_image::guard::MAX_PNM_TEXT_BYTES;
    for magic in ["P4", "P5", "P6"] {
        let head = format!("{magic}\n8 1\n255\n");
        let path = sparse(dir.path(), "binary.pnm", head.as_bytes(), limit + 1);
        assert!(!text_limit_refused(&path), "{magic}");
    }
    let one = write(dir.path(), "one.pnm", b"P");
    assert!(!text_limit_refused(&one));
    let other = sparse(dir.path(), "other.pnm", b"Q3\n2 2\n255\n", limit + 1);
    assert!(!text_limit_refused(&other));
    let text = sparse(dir.path(), "text.pnm", b"P2\n2 2\n255\n", limit + 1);
    assert!(text_limit_refused(&text));
}

#[test]
fn qoi_headers_report_their_colour_type_and_never_a_reorientation() {
    let dir = tempfile::tempdir().unwrap();
    for (channels, color) in [(3u8, ColorType::Rgb8), (4, ColorType::Rgba8)] {
        let path = write(dir.path(), "kinds.qoi", &qoi_header(7, 5, channels, 0));
        let summary = iqleb_image::read_summary_from_path(&path, None).unwrap();
        assert_eq!(
            (summary.width, summary.height, summary.color_type),
            (7, 5, color)
        );
        let header = read_header_from_path(&path).unwrap();
        assert_eq!(
            (header.width, header.height, header.reoriented),
            (7, 5, false)
        );
        let memory = iqleb_image::read_header_from_memory(&qoi_header(7, 5, channels, 1)).unwrap();
        assert_eq!(
            (memory.width, memory.height, memory.reoriented),
            (7, 5, false)
        );
    }
}
