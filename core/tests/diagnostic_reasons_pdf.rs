use std::collections::BTreeSet;
use std::fs;
use std::io::Cursor;

use crate::common::reason_locales::assert_reasons;
use image::{DynamicImage, ImageFormat, Rgb, RgbImage};
use iqleb_core::rich_content::{diagnostic_reason_ids, Diagnostic};
use iqleb_core::{
    convert as convert_file, rich_content::pdf_to_docx, ConversionCancellation, ConvertOptions,
    OutputFormat,
};
use tempfile::TempDir;

const IMAGE_HEAD: &str =
    "<< /Type /XObject /Subtype /Image /Width 1 /Height 1 /ColorSpace /DeviceRGB /BitsPerComponent 8";

fn jpeg() -> Vec<u8> {
    let image = DynamicImage::ImageRgb8(RgbImage::from_pixel(1, 1, Rgb([0xD2, 0x28, 0x28])));
    let mut output = Cursor::new(Vec::new());
    image.write_to(&mut output, ImageFormat::Jpeg).unwrap();
    output.into_inner()
}

fn stream(dictionary: &str, data: &[u8]) -> Vec<u8> {
    [
        format!("{dictionary} /Length {} >>\nstream\n", data.len()).as_bytes(),
        data,
        b"\nendstream",
    ]
    .concat()
}

fn image(extra: &str, data: &[u8]) -> Vec<u8> {
    stream(&format!("{IMAGE_HEAD} {extra}"), data)
}

fn jpeg_image() -> Vec<u8> {
    image("/Filter /DCTDecode", &jpeg())
}

fn flate_image() -> Vec<u8> {
    image("/Filter /FlateDecode", b"abcd")
}

fn form(content: &str, resources: &str) -> Vec<u8> {
    stream(
        &format!(
            "<< /Type /XObject /Subtype /Form /BBox [0 0 612 792] /Resources << {resources} >>"
        ),
        content.as_bytes(),
    )
}

fn pdf<C: AsRef<[u8]>>(
    pages: &[(C, String)],
    catalog: &str,
    resources: &str,
    extras: &[Vec<u8>],
    trailer: &str,
) -> Vec<u8> {
    let first = 4 + extras.len();
    let kids = (0..pages.len())
        .map(|index| format!("{} 0 R", first + 2 * index))
        .collect::<Vec<_>>()
        .join(" ");
    let mut objects: Vec<Vec<u8>> = vec![
        format!("<< /Type /Catalog /Pages 2 0 R {catalog} >>").into_bytes(),
        format!("<< /Type /Pages /Kids [{kids}] /Count {} >>", pages.len()).into_bytes(),
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_vec(),
    ];
    objects.extend(extras.iter().cloned());
    for (index, (content, page_extra)) in pages.iter().enumerate() {
        objects.push(
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents {} 0 R /Resources << /Font << /F1 3 0 R >> {resources} >> {page_extra} >>",
                first + 2 * index + 1
            )
            .into_bytes(),
        );
        objects.push(stream("<<", content.as_ref()));
    }
    let mut data = b"%PDF-1.4\n".to_vec();
    for (index, object) in objects.iter().enumerate() {
        data.extend_from_slice(format!("{} 0 obj\n", index + 1).as_bytes());
        data.extend_from_slice(object);
        data.extend_from_slice(b"\nendobj\n");
    }
    data.extend_from_slice(format!("trailer << /Root 1 0 R {trailer} >>\n%%EOF\n").as_bytes());
    data
}

fn single(content: impl AsRef<[u8]>, resources: &str, extras: &[Vec<u8>]) -> Vec<u8> {
    pdf(&[(content, String::new())], "", resources, extras, "")
}

fn convert(bytes: &[u8]) -> Vec<Diagnostic> {
    let directory = TempDir::new().unwrap();
    let source = directory.path().join("in.pdf");
    let destination = directory.path().join("out.docx");
    fs::write(&source, bytes).unwrap();
    pdf_to_docx(&source, &destination, &ConversionCancellation::new())
        .expect("the PDF converts")
        .diagnostics
}

fn check(bytes: &[u8], expected: &[&str], seen: &mut BTreeSet<String>) {
    let diagnostics = convert(bytes);
    assert_reasons(&diagnostics, seen);
    let ids: BTreeSet<_> = diagnostics
        .iter()
        .filter_map(|diagnostic| diagnostic.reason.as_ref())
        .map(|reason| reason.id.as_str())
        .collect();
    for id in expected {
        assert!(ids.contains(id), "{id} missing from {ids:?}");
    }
}

fn place(name: &str) -> String {
    format!("q 10 0 0 10 10 10 cm /{name} Do Q ")
}

const SHOWN: &str = "BT /F1 12 Tf 72 720 Td (Hello) Tj ET ";
const CONTROLS: &str = "BT /F1 12 Tf 72 700 Td (a\\001b\\rc) Tj ET ";

fn geometry_reflow_and_document_level_reasons(seen: &mut BTreeSet<String>) {
    check(
        &single(SHOWN, "", &[]),
        &["pdf-fixed-page-geometry-reflowed"],
        seen,
    );
    let filespec = |file: &str, stream: u32| {
        format!("<< /Type /Filespec /F ({file}) /UF ({file}) /EF << /F {stream} 0 R >> >>")
            .into_bytes()
    };
    let attached = || stream("<< /Type /EmbeddedFile", b"attached text");
    let names = |files: &str| format!("/Names << /EmbeddedFiles << /Names [{files}] >> >>");
    check(
        &pdf(
            &[(SHOWN.to_owned(), String::new())],
            &names("(a.txt) 4 0 R"),
            "",
            &[filespec("a.txt", 5), attached()],
            "",
        ),
        &["pdf-attachment-omitted"],
        seen,
    );
    check(
        &pdf(
            &[(SHOWN.to_owned(), String::new())],
            &names("(a.txt) 4 0 R (b.txt) 6 0 R"),
            "",
            &[
                filespec("a.txt", 5),
                attached(),
                filespec("b.txt", 7),
                attached(),
            ],
            "",
        ),
        &["pdf-attachment-omitted"],
        seen,
    );
    check(
        &pdf(
            &[(SHOWN.to_owned(), String::new())],
            "",
            "",
            &[b"<< /Title <FEFF00> >>".to_vec()],
            "/Info 4 0 R",
        ),
        &["pdf-document-property-undecodable"],
        seen,
    );
}

fn control_characters_use_the_shared_text_reasons(seen: &mut BTreeSet<String>) {
    check(
        &single("BT /F1 12 Tf 72 720 Td (a\\001b) Tj ET", "", &[]),
        &["text-control-removed-on-page"],
        seen,
    );
    check(
        &single(CONTROLS, "", &[]),
        &[
            "text-control-removed-on-page",
            "text-carriage-return-replaced-on-page",
        ],
        seen,
    );
}

fn annotation(contents: &str) -> Vec<u8> {
    format!("<< /Type /Annot /Subtype /FreeText /Rect [10 10 200 40] /Contents ({contents}) >>")
        .into_bytes()
}

fn repaired_annotation_text_reasons(seen: &mut BTreeSet<String>) {
    let bad = "co\\255operate";
    check(
        &pdf(
            &[(SHOWN.to_owned(), "/Annots [4 0 R]".to_owned())],
            "",
            "",
            &[annotation(bad)],
            "",
        ),
        &["pdf-annotation-text-repaired-on-page"],
        seen,
    );
    check(
        &pdf(
            &[(SHOWN.to_owned(), "/Annots [4 0 R 5 0 R]".to_owned())],
            "",
            "",
            &[annotation(bad), annotation(bad)],
            "",
        ),
        &["pdf-annotation-text-repaired-on-page"],
        seen,
    );
}

fn image_only_pages_reason(seen: &mut BTreeSet<String>) {
    let page = "q 612 0 0 792 0 0 cm /Im1 Do Q".to_owned();
    check(
        &pdf(
            &[(page.clone(), String::new())],
            "",
            "/XObject << /Im1 4 0 R >>",
            &[jpeg_image()],
            "",
        ),
        &["pdf-image-only-page-preserved"],
        seen,
    );
    check(
        &pdf(
            &[(page.clone(), String::new()), (page, String::new())],
            "",
            "/XObject << /Im1 4 0 R >>",
            &[jpeg_image()],
            "",
        ),
        &["pdf-image-only-page-preserved"],
        seen,
    );
}

fn markdown_diagnostics(bytes: &[u8]) -> Vec<Diagnostic> {
    let directory = TempDir::new().unwrap();
    let source = directory.path().join("in.pdf");
    let destination = directory.path().join("out.md");
    fs::write(&source, bytes).unwrap();
    let options = ConvertOptions {
        to: OutputFormat::Markdown,
        ..ConvertOptions::default()
    };
    convert_file(&source, &destination, &options, |_| {})
        .expect("the PDF converts to Markdown")
        .document
        .expect("document summary")
        .diagnostics
}

fn check_markdown(bytes: &[u8], expected: &[&str], seen: &mut BTreeSet<String>) {
    let diagnostics = markdown_diagnostics(bytes);
    let ids: BTreeSet<_> = diagnostics
        .iter()
        .filter_map(|diagnostic| diagnostic.reason.as_ref())
        .map(|reason| reason.id.as_str())
        .collect();
    for id in expected {
        assert!(ids.contains(id), "{id} missing from {ids:?}");
    }
    assert_reasons(&diagnostics, seen);
}

fn markdown_route_reasons(seen: &mut BTreeSet<String>) {
    let scan = "q 612 0 0 792 0 0 cm /Im1 Do Q".to_owned();
    let page = |content: &str| (content.to_owned(), String::new());
    let one_scan = pdf(
        &[page(SHOWN), page(&scan)],
        "",
        "/XObject << /Im1 4 0 R >>",
        &[jpeg_image()],
        "",
    );
    check_markdown(
        &one_scan,
        &[
            "pdf-fixed-page-geometry-reflowed-markdown",
            "pdf-image-only-page-omitted",
        ],
        seen,
    );
    let two_scans = pdf(
        &[page(SHOWN), page(&scan), page(&scan)],
        "",
        "/XObject << /Im1 4 0 R >>",
        &[jpeg_image()],
        "",
    );
    check_markdown(&two_scans, &["pdf-image-only-page-omitted"], seen);
    check_markdown(
        &single(SHOWN, "", &[]),
        &["pdf-fixed-page-geometry-reflowed-markdown"],
        seen,
    );
}

#[test]
fn markdown_route_reasons_are_produced_and_translated() {
    markdown_route_reasons(&mut BTreeSet::new());
}

fn omission_images() -> Vec<Vec<u8>> {
    vec![
        flate_image(),
        image("", b"abcd"),
        image("/Filter /DCTDecode /SMask 12 0 R", b"abcd"),
        image("/Filter /DCTDecode /Mask [0 0]", b"abcd"),
        image("/Filter /DCTDecode /Mask 12 0 R", b"abcd"),
        image("/Filter /DCTDecode /SMaskInData 1", b"abcd"),
        image("/Filter /DCTDecode /Decode [1 0 1 0 1 0]", b"abcd"),
        image("/Filter [/ASCIIHexDecode /DCTDecode]", b"zz>"),
    ]
}

fn omitted_xobject_and_form_image_reasons(seen: &mut BTreeSet<String>) {
    let mut extras = omission_images();
    let names: Vec<String> = (1..=8).map(|index| format!("Im{index}")).collect();
    let resources = names
        .iter()
        .enumerate()
        .map(|(index, name)| format!("/{name} {} 0 R", index + 4))
        .collect::<Vec<_>>()
        .join(" ");
    let inner = names.iter().map(|name| place(name)).collect::<String>();
    extras.push(form(&inner, &format!("/XObject << {resources} >>")));
    let content = format!("{SHOWN}{inner}{}", place("Fm1"));
    let page_resources = format!("/XObject << {resources} /Fm1 12 0 R >>");
    let mut expected = Vec::new();
    for kind in [
        "stored",
        "unfiltered",
        "soft-mask",
        "colour-key-mask",
        "stencil-mask",
        "soft-mask-in-data",
        "decode",
        "invalid-stage",
    ] {
        expected.push(format!("pdf-xobject-omitted-{kind}"));
        expected.push(format!("pdf-form-image-omitted-{kind}"));
    }
    let expected: Vec<&str> = expected.iter().map(String::as_str).collect();
    check(&single(&content, &page_resources, &extras), &expected, seen);
}

fn heavy_page(repeats: usize) -> String {
    format!(
        "{SHOWN}{}",
        format!("{}{}", place("Im1"), place("Fm1")).repeat(repeats)
    )
}

fn heavy_extras() -> Vec<Vec<u8>> {
    vec![
        flate_image(),
        form(&place("Im1"), "/XObject << /Im1 4 0 R >>"),
    ]
}

const HEAVY_RESOURCES: &str = "/XObject << /Im1 4 0 R /Fm1 5 0 R >>";

fn collapsed_summaries_on_one_page_and_on_many_pages(seen: &mut BTreeSet<String>) {
    let mut extras = heavy_extras();
    extras.push(annotation("co\\255operate"));
    extras.push(annotation("co\\255operate"));
    check(
        &pdf(
            &[
                (format!("{CONTROLS}{SHOWN}"), "/Annots [6 0 R]".to_owned()),
                (format!("{CONTROLS}{SHOWN}"), "/Annots [7 0 R]".to_owned()),
                (heavy_page(600), String::new()),
            ],
            "",
            HEAVY_RESOURCES,
            &extras,
            "",
        ),
        &[
            "pdf-annotation-text-repaired-on-pages",
            "text-control-removed-on-pages",
            "text-carriage-return-replaced-on-pages",
            "pdf-xobjects-omitted-on-page",
            "pdf-form-images-omitted-on-page",
        ],
        seen,
    );
    check(
        &pdf(
            &[
                (heavy_page(300), String::new()),
                (heavy_page(300), String::new()),
            ],
            "",
            HEAVY_RESOURCES,
            &heavy_extras(),
            "",
        ),
        &[
            "pdf-xobjects-omitted-on-pages",
            "pdf-form-images-omitted-on-pages",
        ],
        seen,
    );
}

fn inline_image_reasons(seen: &mut BTreeSet<String>) {
    let mut content = format!(
        "{SHOWN}q 100 0 0 100 72 500 cm\nBI /W 2 /H 2 /BPC 8 /CS /G ID\n\x01\x02\x03\x04\nEI\nQ\n"
    )
    .into_bytes();
    content.extend_from_slice(
        b"q 100 0 0 100 72 300 cm\nBI /W 1 /H 1 /BPC 8 /CS /RGB /F /DCT /D [1 0 1 0 1 0] ID\n",
    );
    content.extend_from_slice(&jpeg());
    content.extend_from_slice(
        b"\nEI\nQ\nq 100 0 0 100 72 100 cm\nBI /W 1 /H 1 /BPC 8 /CS /RGB /F /DCT ID\n",
    );
    check(
        &single(content, "", &[]),
        &[
            "pdf-inline-image-not-jpeg",
            "pdf-inline-image-remapped",
            "pdf-inline-image-unreadable",
        ],
        seen,
    );
}

fn outside_pdf(pages: &[(usize, usize)]) -> Vec<u8> {
    let pages: Vec<(String, String)> = pages
        .iter()
        .map(|(text, pictures)| {
            let mut content = SHOWN.to_owned();
            content.push_str(&"BT /F1 12 Tf 2000 720 Td (far) Tj ET ".repeat(*text));
            content.push_str(&"q 10 0 0 10 2000 2000 cm /Im1 Do Q ".repeat(*pictures));
            (content, String::new())
        })
        .collect();
    pdf(&pages, "", "/XObject << /Im1 4 0 R >>", &[jpeg_image()], "")
}

fn outside_page_reasons(seen: &mut BTreeSet<String>) {
    for (pages, expected) in [
        (vec![(1, 0)], "pdf-outside-page-text-on-page"),
        (vec![(2, 0)], "pdf-outside-page-text-on-page"),
        (vec![(1, 0), (1, 0)], "pdf-outside-page-text-on-pages"),
        (vec![(0, 1)], "pdf-outside-page-pictures-on-page"),
        (vec![(0, 2)], "pdf-outside-page-pictures-on-page"),
        (vec![(0, 1), (0, 1)], "pdf-outside-page-pictures-on-pages"),
        (vec![(1, 1)], "pdf-outside-page-text-and-picture-on-page"),
        (vec![(2, 1)], "pdf-outside-page-text-and-picture-on-page"),
        (
            vec![(1, 1), (1, 0)],
            "pdf-outside-page-text-and-picture-on-pages",
        ),
        (vec![(1, 2)], "pdf-outside-page-text-and-pictures-on-page"),
        (vec![(2, 3)], "pdf-outside-page-text-and-pictures-on-page"),
        (
            vec![(1, 2), (1, 0)],
            "pdf-outside-page-text-and-pictures-on-pages",
        ),
    ] {
        check(&outside_pdf(&pages), &[expected], seen);
    }
}

fn optional_content_reasons(seen: &mut BTreeSet<String>) {
    let hidden = "/OC /MC0 BDC BT /F1 12 Tf 72 700 Td (in the layer) Tj ET EMC ";
    let unknown = "/OC /Missing BDC BT /F1 12 Tf 72 680 Td (unknown) Tj ET EMC ";
    check(
        &pdf(
            &[(format!("{SHOWN}{hidden}{unknown}"), String::new())],
            "/OCProperties << /OCGs [4 0 R] /D << /OFF [4 0 R] >> >>",
            "/Properties << /MC0 4 0 R >>",
            &[b"<< /Type /OCG /Name (L) >>".to_vec()],
            "",
        ),
        &[
            "pdf-optional-content-hidden",
            "pdf-optional-content-unresolved",
        ],
        seen,
    );
    check(
        &pdf(
            &[(
                format!("{SHOWN}{hidden}{hidden}{unknown}{unknown}"),
                String::new(),
            )],
            "/OCProperties << /OCGs [4 0 R] /D << /OFF [4 0 R] >> >>",
            "/Properties << /MC0 4 0 R >>",
            &[b"<< /Type /OCG /Name (L) >>".to_vec()],
            "",
        ),
        &[
            "pdf-optional-content-hidden",
            "pdf-optional-content-unresolved",
        ],
        seen,
    );
}

fn invisible_text_reasons(seen: &mut BTreeSet<String>) {
    let invisible = "BT /F1 12 Tf 3 Tr 72 700 Td (ocr) Tj ET ";
    let page = |runs: usize| (format!("{SHOWN}{}", invisible.repeat(runs)), String::new());
    check(
        &pdf(&[page(1)], "", "", &[], ""),
        &["pdf-invisible-text-omitted"],
        seen,
    );
    check(
        &pdf(&[page(3)], "", "", &[], ""),
        &["pdf-invisible-text-omitted"],
        seen,
    );
    check(
        &pdf(&[page(1), page(2)], "", "", &[], ""),
        &["pdf-invisible-text-omitted-on-pages"],
        seen,
    );
    let scan = |runs: usize| {
        (
            format!(
                "q 400 0 0 100 50 600 cm /Im1 Do Q {}",
                invisible.repeat(runs)
            ),
            String::new(),
        )
    };
    let resources = "/XObject << /Im1 4 0 R >>";
    check(
        &pdf(&[scan(1)], "", resources, &[flate_image()], ""),
        &["pdf-invisible-text-kept"],
        seen,
    );
    check(
        &pdf(&[scan(3)], "", resources, &[flate_image()], ""),
        &["pdf-invisible-text-kept"],
        seen,
    );
    check(
        &pdf(&[scan(1), scan(2)], "", resources, &[flate_image()], ""),
        &["pdf-invisible-text-kept-on-pages"],
        seen,
    );
}

fn drawings_reason(seen: &mut BTreeSet<String>) {
    let drawn = (format!("{SHOWN} 72 72 200 100 re f"), String::new());
    for pages in [vec![drawn.clone()], vec![drawn.clone(), drawn]] {
        check(
            &pdf(&pages, "", "", &[], ""),
            &["pdf-drawings-omitted"],
            seen,
        );
    }
}

fn column_reading_order_reason(seen: &mut BTreeSet<String>) {
    let mut content = String::new();
    for (x, top) in [(72, 700), (330, 693)] {
        for row in 0..6 {
            content += &format!(
                "BT /F1 12 Tf {x} {} Td (Column line {row} of ordinary prose) Tj ET ",
                top - 14 * row
            );
        }
    }
    check(
        &single(content, "", &[]),
        &["pdf-column-reading-order"],
        seen,
    );
}

#[test]
fn every_pdf_reason_id_is_produced_and_translated() {
    let mut seen = BTreeSet::new();
    geometry_reflow_and_document_level_reasons(&mut seen);
    control_characters_use_the_shared_text_reasons(&mut seen);
    repaired_annotation_text_reasons(&mut seen);
    image_only_pages_reason(&mut seen);
    column_reading_order_reason(&mut seen);
    drawings_reason(&mut seen);
    markdown_route_reasons(&mut seen);
    omitted_xobject_and_form_image_reasons(&mut seen);
    collapsed_summaries_on_one_page_and_on_many_pages(&mut seen);
    inline_image_reasons(&mut seen);
    outside_page_reasons(&mut seen);
    optional_content_reasons(&mut seen);
    invisible_text_reasons(&mut seen);
    let missing: Vec<_> = diagnostic_reason_ids()
        .into_iter()
        .filter(|id| id.starts_with("pdf-") && !seen.contains(*id))
        .collect();
    assert!(missing.is_empty(), "{missing:?}");
}
