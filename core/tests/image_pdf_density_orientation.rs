use crate::common::options::pdf_options;
use crate::common::write_file;
use crate::images::png_chunk;
use std::io::Cursor;
use std::path::Path;

use iqleb_core::{ConvertOptions, PdfPageOptions, PdfPageSize, SheetSelector};

const WIDTH: u32 = 50;
const HEIGHT: u32 = 30;
const DENSITIES: [(f64, f64); 3] = [(300.0, 150.0), (72.0, 144.0), (150.0, 150.0)];

fn expected(orientation: u8, density: (f64, f64)) -> (f64, f64) {
    let (width, height) = (f64::from(WIDTH), f64::from(HEIGHT));
    if (5..=8).contains(&orientation) {
        (height / density.1 * 72.0, width / density.0 * 72.0)
    } else {
        (width / density.0 * 72.0, height / density.1 * 72.0)
    }
}

fn png(orientation: u8, density: (f64, f64)) -> Vec<u8> {
    let mut plain = Vec::new();
    image::DynamicImage::ImageRgb8(image::RgbImage::from_fn(WIDTH, HEIGHT, |x, y| {
        image::Rgb([(x * 5) as u8, (y * 8) as u8, 0])
    }))
    .write_to(&mut Cursor::new(&mut plain), image::ImageFormat::Png)
    .unwrap();
    let per_metre = |dpi: f64| (dpi / 0.0254).round() as u32;
    let mut phys = per_metre(density.0).to_be_bytes().to_vec();
    phys.extend(per_metre(density.1).to_be_bytes());
    phys.push(1);
    let mut exif = b"MM\0*\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0".to_vec();
    exif.extend([orientation, 0, 0, 0, 0, 0]);
    [
        &plain[..33],
        &png_chunk(b"pHYs", &phys),
        &png_chunk(b"eXIf", &exif),
        &plain[33..],
    ]
    .concat()
}

fn animated_png(orientation: u8, density: (f64, f64)) -> Vec<u8> {
    let still = png(orientation, density);
    let mut data = Vec::new();
    let mut at = 33;
    while at < still.len() {
        let length = u32::from_be_bytes(still[at..at + 4].try_into().unwrap()) as usize;
        if &still[at + 4..at + 8] == b"IDAT" {
            data.extend(&still[at + 8..at + 8 + length]);
        }
        at += 12 + length;
    }
    let frame_control = |sequence: u32| {
        let mut control = sequence.to_be_bytes().to_vec();
        control.extend(WIDTH.to_be_bytes());
        control.extend(HEIGHT.to_be_bytes());
        control.extend([0; 8]);
        control.extend([0, 1, 0, 10, 0, 0]);
        png_chunk(b"fcTL", &control)
    };
    let mut second = 2u32.to_be_bytes().to_vec();
    second.extend(&data);
    let metadata_end = still.windows(4).position(|kind| kind == b"IDAT").unwrap() - 4;
    [
        &still[..metadata_end],
        &png_chunk(b"acTL", &[0, 0, 0, 2, 0, 0, 0, 0]),
        &frame_control(0),
        &png_chunk(b"IDAT", &data),
        &frame_control(1),
        &png_chunk(b"fdAT", &second),
        &png_chunk(b"IEND", &[]),
    ]
    .concat()
}

fn rational(value: f64) -> [u8; 8] {
    let mut bytes = (value as u32).to_le_bytes().to_vec();
    bytes.extend(1u32.to_le_bytes());
    bytes.try_into().unwrap()
}

fn tiff(pages: &[(u8, (f64, f64))], unit: u16) -> Vec<u8> {
    let pixels = vec![0x7fu8; (WIDTH * HEIGHT * 3) as usize];
    let entries = 13u16;
    let ifd_len = 2 + usize::from(entries) * 12 + 4;
    let extra_len = 6 + 16;
    let page_len = ifd_len + extra_len + pixels.len();
    let mut bytes = b"II*\0\x08\0\0\0".to_vec();
    for (index, (orientation, density)) in pages.iter().enumerate() {
        let start = 8 + index * page_len;
        let extra = start + ifd_len;
        let data = extra + extra_len;
        let next = if index + 1 < pages.len() {
            (start + page_len) as u32
        } else {
            0
        };
        let short = |tag: u16, value: u16| {
            [
                &tag.to_le_bytes()[..],
                &3u16.to_le_bytes(),
                &1u32.to_le_bytes(),
                &value.to_le_bytes(),
                &[0, 0],
            ]
            .concat()
        };
        let long = |tag: u16, value: u32| {
            [
                &tag.to_le_bytes()[..],
                &4u16.to_le_bytes(),
                &1u32.to_le_bytes(),
                &value.to_le_bytes(),
            ]
            .concat()
        };
        let at = |tag: u16, kind: u16, count: u32, offset: usize| {
            [
                &tag.to_le_bytes()[..],
                &kind.to_le_bytes(),
                &count.to_le_bytes(),
                &(offset as u32).to_le_bytes(),
            ]
            .concat()
        };
        bytes.extend(entries.to_le_bytes());
        for entry in [
            long(256, WIDTH),
            long(257, HEIGHT),
            at(258, 3, 3, extra),
            short(259, 1),
            short(262, 2),
            long(273, data as u32),
            short(274, u16::from(*orientation)),
            short(277, 3),
            long(278, HEIGHT),
            long(279, pixels.len() as u32),
            at(282, 5, 1, extra + 6),
            at(283, 5, 1, extra + 14),
            short(296, unit),
        ] {
            bytes.extend(entry);
        }
        bytes.extend(next.to_le_bytes());
        for bits in [8u16; 3] {
            bytes.extend(bits.to_le_bytes());
        }
        bytes.extend(rational(density.0));
        bytes.extend(rational(density.1));
        bytes.extend(&pixels);
    }
    bytes
}

fn sizes(input: &Path, options: &ConvertOptions) -> Vec<(f64, f64)> {
    let output = input.with_extension("pdf");
    iqleb_core::convert(input, &output, options, |_| {}).unwrap();
    let text = String::from_utf8_lossy(&std::fs::read(&output).unwrap()).into_owned();
    text.split("/MediaBox [")
        .skip(1)
        .map(|rest| {
            let numbers: Vec<f64> = rest[..rest.find(']').unwrap()]
                .split_whitespace()
                .map(|number| number.parse().unwrap())
                .collect();
            (numbers[2], numbers[3])
        })
        .collect()
}

fn near(actual: (f64, f64), wanted: (f64, f64), label: &str) {
    assert!(
        (actual.0 - wanted.0).abs() < 0.05 && (actual.1 - wanted.1).abs() < 0.05,
        "{label}: {actual:?} vs {wanted:?}"
    );
}

fn selecting(selector: SheetSelector) -> ConvertOptions {
    ConvertOptions {
        sheet: Some(selector),
        ..pdf_options()
    }
}

const PAGES: [(u8, (f64, f64)); 4] = [
    (1, (300.0, 150.0)),
    (6, (72.0, 144.0)),
    (3, (150.0, 300.0)),
    (8, (300.0, 150.0)),
];

#[test]
fn a_png_page_follows_its_orientation_and_density() {
    let dir = tempfile::tempdir().unwrap();
    for orientation in 1..=8u8 {
        for density in DENSITIES {
            let input = write_file(dir.path(), "a.png", png(orientation, density));
            let shown = sizes(&input, &pdf_options());
            assert_eq!(shown.len(), 1);
            near(
                shown[0],
                expected(orientation, density),
                &format!("{orientation} {density:?}"),
            );
        }
    }
}

#[test]
fn every_tiff_page_follows_its_own_orientation_and_density() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "m.tif", tiff(&PAGES, 2));
    let shown = sizes(&input, &pdf_options());
    assert_eq!(shown.len(), PAGES.len());
    for (index, (orientation, density)) in PAGES.iter().enumerate() {
        near(
            shown[index],
            expected(*orientation, *density),
            &format!("page {index}"),
        );
    }
}

#[test]
fn a_selected_tiff_page_uses_its_own_orientation_and_density() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "m.tif", tiff(&PAGES, 2));
    for (index, (orientation, density)) in PAGES.iter().enumerate() {
        let shown = sizes(&input, &selecting(SheetSelector::Index(index)));
        assert_eq!(shown.len(), 1);
        near(
            shown[0],
            expected(*orientation, *density),
            &format!("page {index}"),
        );
    }
}

#[test]
fn page_all_gives_each_tiff_page_its_own_size() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "m.tif", tiff(&PAGES, 2));
    let shown = sizes(&input, &selecting(SheetSelector::All));
    assert_eq!(shown.len(), PAGES.len());
    for (index, (orientation, density)) in PAGES.iter().enumerate() {
        near(
            shown[index],
            expected(*orientation, *density),
            &format!("page {index}"),
        );
    }
}

#[test]
fn a_tiff_whose_first_page_is_turned_does_not_swap_the_upright_pages() {
    let dir = tempfile::tempdir().unwrap();
    let pages = [
        (6, (300.0, 150.0)),
        (1, (300.0, 150.0)),
        (2, (300.0, 150.0)),
    ];
    let input = write_file(dir.path(), "m.tif", tiff(&pages, 2));
    let shown = sizes(&input, &pdf_options());
    for (index, (orientation, density)) in pages.iter().enumerate() {
        near(
            shown[index],
            expected(*orientation, *density),
            &format!("page {index}"),
        );
    }
}

#[test]
fn a4_picks_portrait_or_landscape_from_the_corrected_size() {
    let dir = tempfile::tempdir().unwrap();
    let options = ConvertOptions {
        pdf: PdfPageOptions::new(PdfPageSize::A4, 0).unwrap(),
        ..pdf_options()
    };
    let upright = write_file(dir.path(), "u.png", png(2, (300.0, 150.0)));
    let turned = write_file(dir.path(), "t.png", png(5, (300.0, 150.0)));
    let a4 = (595.28, 841.89);
    near(sizes(&upright, &options)[0], a4, "mirrored");
    near(sizes(&turned, &options)[0], (a4.1, a4.0), "turned");
}

#[test]
fn a_centimetre_tiff_page_converts_its_unit_before_the_swap() {
    let dir = tempfile::tempdir().unwrap();
    let pages = [(6, (118.0, 59.0)), (2, (118.0, 59.0))];
    let input = write_file(dir.path(), "cm.tif", tiff(&pages, 3));
    let shown = sizes(&input, &pdf_options());
    for (index, (orientation, (x, y))) in pages.iter().enumerate() {
        near(
            shown[index],
            expected(*orientation, (x * 2.54, y * 2.54)),
            &format!("page {index}"),
        );
    }
}

#[test]
fn every_animated_png_frame_follows_the_orientation_and_density() {
    let dir = tempfile::tempdir().unwrap();
    for orientation in 1..=8u8 {
        let density = (300.0, 150.0);
        let input = write_file(dir.path(), "a.png", animated_png(orientation, density));
        for selector in [SheetSelector::All, SheetSelector::Index(1)] {
            let shown = sizes(&input, &selecting(selector));
            assert!(!shown.is_empty());
            for size in shown {
                near(
                    size,
                    expected(orientation, density),
                    &format!("{orientation}"),
                );
            }
        }
    }
}
