use std::io;
use std::path::{Path, PathBuf};

use super::*;

#[path = "../../tests/image_pdf/support/images.rs"]
#[allow(dead_code)]
mod images;
#[path = "../../tests/image_pdf/support/paged_tiff.rs"]
#[allow(dead_code)]
mod paged_tiff;
#[path = "../../tests/image_pdf/support/pdf_reader.rs"]
#[allow(dead_code)]
mod pdf_reader;

use images::{encoded, gradient, write};
use pdf_reader::{close, Parsed};

fn pdf_options() -> ConvertOptions {
    ConvertOptions {
        to: OutputFormat::Pdf,
        ..ConvertOptions::default()
    }
}

#[test]
fn every_orientation_draws_the_stored_jpeg_the_way_decoding_shows_it() {
    let dir = tempfile::tempdir().unwrap();
    let jpeg = encoded(&gradient(6, 4), image::ImageFormat::Jpeg);
    for orientation in 1..=8u8 {
        let mut tiff = b"MM\0\x2a\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0".to_vec();
        tiff.extend([orientation, 0, 0, 0, 0, 0, 0]);
        let segment = [b"Exif\0\0".to_vec(), tiff].concat();
        let mut oriented = jpeg[..2].to_vec();
        oriented.extend([0xFF, 0xE1]);
        oriented.extend(((segment.len() + 2) as u16).to_be_bytes());
        oriented.extend(&segment);
        oriented.extend(&jpeg[2..]);
        let input = write(dir.path(), "o.jpg", &oriented);
        let output = dir.path().join("o.pdf");
        crate::convert(&input, &output, &pdf_options(), |_| {}).unwrap();
        let page = &Parsed::read(&output).pages()[0];
        let shown = iqleb_image::decode_from_path(&input).unwrap();
        let (width, height) = (
            f64::from(shown.width()) * 0.75,
            f64::from(shown.height()) * 0.75,
        );
        close(&page.media, &[0.0, 0.0, width, height]);
        let rect = layout::Rect {
            x: 0.0,
            y: 0.0,
            width,
            height,
        };
        close(&page.matrix, &layout::image_matrix(rect, orientation));
    }
}

#[test]
fn the_page_ceiling_is_checked_before_any_image_is_decoded() {
    let dir = tempfile::tempdir().unwrap();
    let png = encoded(&gradient(2, 2), image::ImageFormat::Png);
    let inputs: Vec<PathBuf> = (0..3)
        .map(|index| write(dir.path(), &format!("{index}.png"), &png))
        .collect();
    let inputs: Vec<&Path> = inputs.iter().map(PathBuf::as_path).collect();
    let output = dir.path().join("out.pdf");
    let count = iqleb_image::frame_count;
    let error = plan::plan(&inputs, &output, None, None, 2, count).unwrap_err();
    assert_eq!(error.kind(), "write-failed");
    assert!(error.to_string().contains("more than 2 pages"));
    assert_eq!(
        plan::plan(&inputs, &output, None, None, 3, count)
            .unwrap()
            .0
            .len(),
        3
    );
}

#[test]
fn a_page_plan_over_the_ceiling_is_refused_like_the_conversion() {
    let dir = tempfile::tempdir().unwrap();
    let pages = vec![paged_tiff::page(2, 2); 5];
    let input = write(dir.path(), "five.tif", &paged_tiff::paged_tiff(&pages).0);
    let options = PdfPageOptions::default();
    let error = page_plan::plan_pages_within(&input, options, None, 4).unwrap_err();
    assert_eq!(error.kind(), "write-failed");
    assert!(error.to_string().contains("more than 4 pages"));
    let plan = page_plan::plan_pages_within(&input, options, None, 5).unwrap();
    assert_eq!(plan.total_pages, 5);
    let one = Some(crate::format::SheetSelector::Index(4));
    let plan = page_plan::plan_pages_within(&input, options, one.as_ref(), 1).unwrap();
    assert_eq!(plan.pages[0].frame, 4);
}

#[test]
fn write_errors_are_told_apart_from_read_errors_and_size_limits() {
    let (input, output) = (Path::new("in.png"), Path::new("out.pdf"));
    let sink = io::Error::other(writer::SinkFailed(io::Error::other("disk full")));
    let error = map_io(input, output, sink);
    assert_eq!(error.kind(), "write-failed");
    assert!(error.to_string().contains("out.pdf") && error.to_string().contains("disk full"));
    let error = map_io(input, output, io::Error::other(OutputTooLarge));
    assert_eq!(error.kind(), "write-failed");
    assert!(error.to_string().contains("9,999,999,999 bytes"));
    let error = map_io(input, output, io::Error::from(io::ErrorKind::UnexpectedEof));
    assert_eq!(error.kind(), "io");
    assert!(error.to_string().contains("in.png"));
}

#[test]
fn a_cancel_between_rows_reports_a_cancelled_conversion() {
    let (input, output) = (Path::new("in.png"), Path::new("out.pdf"));
    let image = DecodedImage::from_rgba8(1, 3, vec![0; 12]).unwrap();
    let raster = image.pdf_raster();
    let mut document = Document::start(Vec::new(), PdfPageOptions::default()).unwrap();
    let error = document
        .add_page(
            &Picture::Raster(raster),
            Resolution { x: 96.0, y: 96.0 },
            &|| true,
        )
        .unwrap_err();
    assert_eq!(map_io(input, output, error).kind(), "cancelled");
}
