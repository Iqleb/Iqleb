mod support {
    pub mod declared_tiff;
}

use iqleb_image::{decode_from_path, inspect_summary, read_summary_from_path, ColorType};
use support::declared_tiff::{declared_tiff, Declared};

struct Layout {
    name: &'static str,
    photometric: u16,
    samples: u16,
    bits: u16,
    tags: Vec<(u16, Vec<u16>)>,
    expected: ColorType,
}

fn layout(
    name: &'static str,
    photometric: u16,
    samples: u16,
    bits: u16,
    tags: Vec<(u16, Vec<u16>)>,
    expected: ColorType,
) -> Layout {
    Layout {
        name,
        photometric,
        samples,
        bits,
        tags,
        expected,
    }
}

const EXTRA: u16 = 338;
const COLOUR_MAP: u16 = 320;
const SAMPLE_FORMAT: u16 = 339;

fn formats(format: u16, samples: u16) -> (u16, Vec<u16>) {
    (SAMPLE_FORMAT, vec![format; samples.into()])
}

fn layouts() -> Vec<Layout> {
    vec![
        layout("grey 8", 1, 1, 8, vec![], ColorType::L8),
        layout("grey 16", 1, 1, 16, vec![], ColorType::L16),
        layout("rgb 8", 2, 3, 8, vec![], ColorType::Rgb8),
        layout("rgb 16", 2, 3, 16, vec![], ColorType::Rgb16),
        layout("rgba 8", 2, 4, 8, vec![(EXTRA, vec![2])], ColorType::Rgba8),
        layout("cmyk 8", 5, 4, 8, vec![], ColorType::Rgb8),
        layout("cmyk 16", 5, 4, 16, vec![], ColorType::Rgb16),
        layout(
            "palette",
            3,
            1,
            8,
            vec![(COLOUR_MAP, vec![0; 768])],
            ColorType::Rgb8,
        ),
        layout(
            "float grey",
            1,
            1,
            32,
            vec![formats(3, 1)],
            ColorType::Rgb32F,
        ),
        layout(
            "float rgb 64",
            2,
            3,
            64,
            vec![formats(3, 3)],
            ColorType::Rgb32F,
        ),
        layout(
            "float rgba 64",
            2,
            4,
            64,
            vec![formats(3, 4), (EXTRA, vec![2])],
            ColorType::Rgba32F,
        ),
        layout(
            "float rgb with a spare sample",
            2,
            4,
            32,
            vec![formats(3, 4), (EXTRA, vec![0])],
            ColorType::Rgb32F,
        ),
        layout(
            "float rgba with a spare sample",
            2,
            5,
            32,
            vec![formats(3, 5), (EXTRA, vec![2, 0])],
            ColorType::Rgba32F,
        ),
        layout(
            "associated rgba 8",
            2,
            4,
            8,
            vec![(EXTRA, vec![1])],
            ColorType::Rgba8,
        ),
        layout(
            "associated rgba 16",
            2,
            4,
            16,
            vec![(EXTRA, vec![1])],
            ColorType::Rgba16,
        ),
        layout(
            "grey alpha 8",
            1,
            2,
            8,
            vec![(EXTRA, vec![2])],
            ColorType::La8,
        ),
        layout(
            "grey alpha 16",
            1,
            2,
            16,
            vec![(EXTRA, vec![2])],
            ColorType::La16,
        ),
        layout("grey 4", 1, 1, 4, vec![], ColorType::L8),
        layout("signed grey 8", 1, 1, 8, vec![formats(2, 1)], ColorType::L8),
        layout(
            "signed grey 16",
            1,
            1,
            16,
            vec![formats(2, 1)],
            ColorType::L16,
        ),
        layout("grey 32", 1, 1, 32, vec![formats(1, 1)], ColorType::L16),
        layout(
            "rgb with two spare samples 8",
            2,
            5,
            8,
            vec![(EXTRA, vec![0, 0])],
            ColorType::Rgb8,
        ),
        layout(
            "rgb with two spare samples 16",
            2,
            5,
            16,
            vec![(EXTRA, vec![0, 0])],
            ColorType::Rgb16,
        ),
        layout(
            "rgba with a spare sample 8",
            2,
            5,
            8,
            vec![(EXTRA, vec![2, 0])],
            ColorType::Rgba8,
        ),
        layout(
            "rgba with a spare sample 16",
            2,
            5,
            16,
            vec![(EXTRA, vec![2, 0])],
            ColorType::Rgba16,
        ),
        layout(
            "cmyk with a spare sample 8",
            5,
            5,
            8,
            vec![(EXTRA, vec![0])],
            ColorType::Rgb8,
        ),
        layout(
            "cmyk with a spare sample 16",
            5,
            5,
            16,
            vec![(EXTRA, vec![0])],
            ColorType::Rgb16,
        ),
    ]
}

#[test]
fn the_header_colour_is_the_colour_the_decode_produces_for_every_layout() {
    for layout in layouts() {
        let bits_per_row = 2 * usize::from(layout.samples) * usize::from(layout.bits);
        let row_bytes = bits_per_row.div_ceil(8);
        let declared = Declared {
            width: 2,
            height: 2,
            bits: layout.bits,
            samples: layout.samples,
            rows_per_strip: 2,
            byte_count: (2 * row_bytes) as u32,
            photometric: Some(layout.photometric),
            tags: layout.tags,
            ..Declared::default()
        };
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("layout.tif");
        std::fs::write(&path, declared_tiff(&declared, &vec![0; 2 * row_bytes])).unwrap();
        let decoded = decode_from_path(&path).unwrap_or_else(|e| panic!("{}: {e}", layout.name));
        assert_eq!(decoded.color_type(), layout.expected, "{}", layout.name);
        let inspected = inspect_summary(&path, None).unwrap();
        let header = read_summary_from_path(&path, None).unwrap();
        assert_eq!(inspected.frames, 1, "{}", layout.name);
        for (color_type, width, height) in [
            (inspected.color_type, inspected.width, inspected.height),
            (header.color_type, header.width, header.height),
        ] {
            assert_eq!(color_type, layout.expected, "{}", layout.name);
            assert_eq!((width, height), (2, 2), "{}", layout.name);
        }
    }
}
