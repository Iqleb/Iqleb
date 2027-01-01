use iqleb_core::{
    convert_images_to_pdf, ConversionCancellation, ConvertOptions, DocumentConversionFidelity,
    OnExisting, PdfOptionError, PdfPageOptions, PdfPageSize, MAX_PDF_MARGIN_MM,
};

use super::support::images::*;
use super::support::pdf_reader::*;
use super::support::*;

#[test]
fn a_png_becomes_one_page_sized_by_its_declared_resolution() {
    let dir = tempfile::tempdir().unwrap();
    let image = gradient(40, 20);
    let input = write(
        dir.path(),
        "photo.png",
        &with_png_density(&encoded(&image, image::ImageFormat::Png), 5_669),
    );
    let output = dir.path().join("photo.pdf");
    let report = convert_to_pdf(&input, &output, &pdf_options());
    let document = report.document.unwrap();
    assert_eq!(document.pages, Some(1));
    assert_eq!(document.fidelity, DocumentConversionFidelity::ImagePages);
    assert_eq!(
        report.output_bytes,
        std::fs::metadata(&output).unwrap().len()
    );
    assert!(report.notes.is_empty());

    let pdf = Parsed::read(&output);
    let pages = pdf.pages();
    assert_eq!(pages.len(), 1);
    let side = 40.0 / (5_669.0 * 0.0254) * 72.0;
    close(&pages[0].media, &[0.0, 0.0, side, side / 2.0]);
    close(&pages[0].matrix, &[side, 0.0, 0.0, side / 2.0, 0.0, 0.0]);
    let xobject = pdf.dictionary(pages[0].image);
    for entry in [
        "/Subtype /Image",
        "/Width 40 ",
        "/Height 20 ",
        "/ColorSpace /DeviceRGB",
        "/BitsPerComponent 8",
    ] {
        assert!(xobject.contains(entry), "{entry} in {xobject}");
    }
    assert!(!xobject.contains("/SMask"));
    assert_eq!(pdf.stream(pages[0].image), image.to_rgb8().into_raw());
}

#[test]
fn an_independent_reader_opens_the_pdf_page_for_page() {
    let dir = tempfile::tempdir().unwrap();
    let inputs = [
        write(
            dir.path(),
            "a.jpg",
            &encoded(&gradient(30, 20), image::ImageFormat::Jpeg),
        ),
        write(
            dir.path(),
            "b.jpg",
            &encoded(&gradient(20, 30), image::ImageFormat::Jpeg),
        ),
    ];
    let output = dir.path().join("out.pdf");
    convert_images_to_pdf(
        &inputs,
        &output,
        &pdf_options(),
        OnExisting::Replace,
        &ConversionCancellation::new(),
        |_| {},
    )
    .unwrap();
    let read = iqleb_core::rich_content::read_pdf(&output).unwrap();
    assert_eq!(read.pages, 2);
    let sizes: Vec<(i64, i64)> = read
        .document
        .pages
        .iter()
        .map(|page| (page.canvas.width_emu, page.canvas.height_emu))
        .collect();
    let emu = |pixels: i64| pixels * 9_525;
    assert_eq!(sizes, [(emu(30), emu(20)), (emu(20), emu(30))]);
}

#[test]
fn paper_sizes_and_margins_shape_every_page() {
    let dir = tempfile::tempdir().unwrap();
    let input = write(
        dir.path(),
        "wide.png",
        &encoded(&gradient(2000, 1000), image::ImageFormat::Png),
    );
    let output = dir.path().join("wide.pdf");
    let options = ConvertOptions {
        pdf: PdfPageOptions::new(PdfPageSize::A4, 10).unwrap(),
        ..pdf_options()
    };
    convert_to_pdf(&input, &output, &options);
    let page = &Parsed::read(&output).pages()[0];
    let (width, height) = (841.889_763_779, 595.275_590_551);
    close(&page.media, &[0.0, 0.0, width, height]);
    let margin = 10.0 / 25.4 * 72.0;
    let drawn = width - 2.0 * margin;
    close(
        &page.matrix,
        &[
            drawn,
            0.0,
            0.0,
            drawn / 2.0,
            margin,
            (height - drawn / 2.0) / 2.0,
        ],
    );
}

#[test]
fn page_options_refuse_what_they_cannot_honour() {
    assert_eq!(
        PdfPageOptions::new(PdfPageSize::Letter, MAX_PDF_MARGIN_MM + 1),
        Err(PdfOptionError::Margin { given: 51 })
    );
    let options = PdfPageOptions::new(PdfPageSize::Letter, MAX_PDF_MARGIN_MM).unwrap();
    assert_eq!(
        (options.page_size(), options.margin_mm()),
        (PdfPageSize::Letter, 50)
    );
    for size in PdfPageSize::ALL {
        assert_eq!(size.token().parse::<PdfPageSize>(), Ok(size));
    }
    assert_eq!(" A4 ".parse::<PdfPageSize>(), Ok(PdfPageSize::A4));
    assert_eq!(
        "legal".parse::<PdfPageSize>(),
        Err(PdfOptionError::PageSize {
            given: "legal".into()
        })
    );
    assert_eq!(PdfPageOptions::default().page_size(), PdfPageSize::Original);
}
