use super::*;

pub(super) fn base_pdf(text: &str) -> Vec<u8> {
    content_pdf(format!("BT /F1 12 Tf 72 720 Td ({text}) Tj ET").as_bytes())
}

pub(super) fn content_pdf(content: &[u8]) -> Vec<u8> {
    let mut data = b"%PDF-1.4\n".to_vec();
    data.extend_from_slice(b"1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n");
    data.extend_from_slice(b"2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n");
    data.extend_from_slice(
        b"3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 5 0 R >> >> /Contents 4 0 R >>\nendobj\n",
    );
    data.extend_from_slice(
        format!("4 0 obj\n<< /Length {} >>\nstream\n", content.len()).as_bytes(),
    );
    data.extend_from_slice(content);
    data.extend_from_slice(b"\nendstream\nendobj\n");
    data.extend_from_slice(
        b"5 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>\nendobj\n",
    );
    data.extend_from_slice(b"xref\n0 1\n0000000000 65535 f \ntrailer\n<< /Size 6 /Root 1 0 R >>\nstartxref\n0\n%%EOF\n");
    data
}

pub(super) fn content_object(text: &str) -> Vec<u8> {
    let content = format!("BT /F1 12 Tf 72 720 Td ({text}) Tj ET");
    format!("4 0 obj\n{}\nendobj\n", stream_object(&content)).into_bytes()
}

pub(super) fn document_text(data: &[u8], limits: &ProcessingLimits) -> Result<String, SafetyError> {
    parse_pdf(data, limits, &WorkControl::default()).map(|report| format!("{:?}", report.document))
}

pub(super) fn font_pdf(content: &str, fonts: &[&str]) -> Vec<u8> {
    let names = (1..=fonts.len())
        .map(|index| format!("/F{index} {} 0 R", index + 4))
        .collect::<Vec<_>>()
        .join(" ");
    let mut data = b"%PDF-1.4\n".to_vec();
    data.extend_from_slice(b"1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n");
    data.extend_from_slice(b"2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n");
    data.extend_from_slice(
        format!("3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << {names} >> >> /Contents 4 0 R >>\nendobj\n").as_bytes(),
    );
    data.extend_from_slice(format!("4 0 obj\n{}\nendobj\n", stream_object(content)).as_bytes());
    for (index, font) in fonts.iter().enumerate() {
        data.extend_from_slice(format!("{} 0 obj\n{font}\nendobj\n", index + 5).as_bytes());
    }
    data.extend_from_slice(b"xref\n0 1\n0000000000 65535 f \ntrailer\n<< /Size 9 /Root 1 0 R >>\nstartxref\n0\n%%EOF\n");
    data
}

pub(super) const HELVETICA_WIN_ANSI: &str =
    "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>";

pub(super) const SYMBOL_FONT: &str = "<< /Type /Font /Subtype /Type1 /BaseFont /Symbol >>";

pub(super) fn refusal(data: &[u8]) -> String {
    let error = parse_pdf(data, &ProcessingLimits::default(), &WorkControl::default())
        .expect_err("undecoded font encoding refuses");
    assert_eq!(error.code(), SafetyCode::UnsupportedFeature);
    error.detail().to_owned()
}

pub(super) fn converts(data: &[u8]) -> String {
    document_text(data, &ProcessingLimits::default()).expect("decodable fonts convert")
}

pub(super) fn encoded_font(encoding: &str) -> String {
    format!("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding {encoding} >>")
}

pub(super) fn decoded(encoding: &str, escaped: &str) -> String {
    let content = format!("BT /F1 12 Tf 72 700 Td ({escaped}) Tj ET");
    converts(&font_pdf(&content, &[&encoded_font(encoding)]))
}

pub(super) fn bare_font(base: &str) -> String {
    format!("<< /Type /Font /Subtype /Type1 /BaseFont /{base} >>")
}

pub(super) fn bare(base: &str, escaped: &str) -> String {
    let content = format!("BT /F1 12 Tf 72 700 Td ({escaped}) Tj ET");
    converts(&font_pdf(&content, &[&bare_font(base)]))
}

pub(super) fn annotated_pdf(annots: &str, objects: &[&str]) -> Vec<u8> {
    let mut data = b"%PDF-1.4\n".to_vec();
    data.extend_from_slice(b"1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n");
    data.extend_from_slice(b"2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n");
    data.extend_from_slice(
        format!("3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 5 0 R >> >> /Contents 4 0 R {annots} >>\nendobj\n").as_bytes(),
    );
    data.extend_from_slice(&content_object("Name:"));
    data.extend_from_slice(
        b"5 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>\nendobj\n",
    );
    for (index, object) in objects.iter().enumerate() {
        data.extend_from_slice(format!("{} 0 obj\n{object}\nendobj\n", index + 6).as_bytes());
    }
    data.extend_from_slice(b"trailer\n<< /Size 20 /Root 1 0 R >>\n%%EOF\n");
    data
}

pub(super) fn widget(entries: &str) -> String {
    format!("<< /Type /Annot /Subtype /Widget {entries} /FT /Tx /Rect [130 710 330 730] >>")
}

pub(super) fn annotated_text(annots: &str, objects: &[&str]) -> String {
    converts(&annotated_pdf(annots, objects))
}

pub(super) fn annotation_diagnostics(data: &[u8], construct: &str) -> Vec<Diagnostic> {
    parse_pdf(data, &ProcessingLimits::default(), &WorkControl::default())
        .expect("annotation converts")
        .document
        .diagnostics
        .into_iter()
        .filter(|diagnostic| diagnostic.construct == construct)
        .collect()
}

pub(super) fn many_page_annotation_pdf(pages: usize, contents: &str) -> Vec<u8> {
    let mut objects = vec![String::new(), String::new()];
    let mut kids = Vec::new();
    for _ in 0..pages {
        objects.push(format!(
            "<< /Type /Annot /Subtype /FreeText /Rect [10 10 200 40] /Contents ({contents}) >>"
        ));
        objects.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] /Annots [{} 0 R] >>",
            objects.len()
        ));
        kids.push(format!("{} 0 R", objects.len()));
    }
    objects[0] = "<< /Type /Catalog /Pages 2 0 R >>".to_owned();
    objects[1] = format!(
        "<< /Type /Pages /Count {pages} /Kids [{}] >>",
        kids.join(" ")
    );
    numbered_pdf(&objects)
}

pub(super) fn numbered_pdf(objects: &[impl AsRef<[u8]>]) -> Vec<u8> {
    let mut data = b"%PDF-1.4\n".to_vec();
    for (index, object) in objects.iter().enumerate() {
        data.extend_from_slice(format!("{} 0 obj\n", index + 1).as_bytes());
        data.extend_from_slice(object.as_ref());
        data.extend_from_slice(b"\nendobj\n");
    }
    data.extend_from_slice(b"trailer\n<< /Size 99999 /Root 1 0 R >>\n%%EOF\n");
    data
}

#[track_caller]
pub(super) fn assert_linear(size: usize, slack: usize, steps: impl Fn(usize) -> usize) {
    let few = steps(size);
    let many = steps(8 * size);
    assert!(few > 0);
    assert!(many <= 8 * few + slack, "{few} {many}");
}

pub(super) fn many_page_warnings(pages: usize, contents: &str, construct: &str) -> Vec<Diagnostic> {
    annotation_diagnostics(&many_page_annotation_pdf(pages, contents), construct)
}

#[derive(Clone, Copy)]
pub(super) enum DocumentLevel {
    InlineImage,
    HiddenLayer,
    Attachment,
}

pub(super) fn tiny_jpeg() -> Vec<u8> {
    let mut jpeg = vec![
        0xff, 0xd8, 0xff, 0xc0, 0x00, 0x11, 0x08, 0x00, 0x10, 0x00, 0x10, 0x03,
    ];
    jpeg.extend_from_slice(&[1, 0x11, 0, 2, 0x11, 0, 3, 0x11, 0]);
    jpeg.extend_from_slice(&[0xff, 0xd9]);
    jpeg
}

pub(super) fn flate(data: &[u8]) -> Vec<u8> {
    use std::io::Write;
    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(data).unwrap();
    encoder.finish().unwrap()
}

pub(super) fn flate_flushed(parts: &[&[u8]], mode: flate2::FlushCompress, level: u32) -> Vec<u8> {
    let mut compressor = flate2::Compress::new(flate2::Compression::new(level), true);
    let mut out = Vec::with_capacity(parts.iter().map(|part| part.len() + 64).sum());
    for part in parts {
        compressor
            .compress_vec(part, &mut out, flate2::FlushCompress::None)
            .unwrap();
        compressor.compress_vec(&[], &mut out, mode).unwrap();
    }
    out
}

pub(super) fn flate_sync_flushed(data: &[u8]) -> Vec<u8> {
    flate_flushed(&[data], flate2::FlushCompress::Sync, 6)
}

pub(super) fn filtered_pdf(filter: &str, data: &[u8]) -> Vec<u8> {
    let base = base_pdf("x");
    let old = content_object("x");
    let at = find_subslice(&base, &old).expect("content object");
    let mut object = format!(
        "4 0 obj\n<< /Length {} /Filter {filter} >>\nstream\n",
        data.len()
    )
    .into_bytes();
    object.extend_from_slice(data);
    object.extend_from_slice(b"\nendstream\nendobj\n");
    let mut out = base[..at].to_vec();
    out.extend_from_slice(&object);
    out.extend_from_slice(&base[at + old.len()..]);
    out
}

pub(super) const LAYER_OFF: &str = "/OCProperties << /OCGs [6 0 R 7 0 R] /D << /OFF [6 0 R] >> >>";

pub(super) const OCG_6: &str = "<< /Type /OCG /Name (L6) >>";

pub(super) fn form_object(dict: &str, content: &[u8]) -> Vec<u8> {
    let mut object = format!(
        "<< /Type /XObject /Subtype /Form /BBox [0 0 612 792] {dict} /Length {} >>\nstream\n",
        content.len()
    )
    .into_bytes();
    object.extend_from_slice(content);
    object.extend_from_slice(b"\nendstream");
    object
}

pub(super) fn form_resources(xobjects: &str) -> String {
    format!("/Resources << /Font << /F1 5 0 R >> /XObject << {xobjects} >> >>")
}

pub(super) fn form_pdf(
    catalog: &str,
    xobjects: &str,
    content: &[u8],
    extra: &[Vec<u8>],
) -> Vec<u8> {
    let mut data = b"%PDF-1.4\n".to_vec();
    data.extend_from_slice(
        format!("1 0 obj\n<< /Type /Catalog /Pages 2 0 R {catalog} >>\nendobj\n").as_bytes(),
    );
    data.extend_from_slice(b"2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n");
    data.extend_from_slice(
        format!("3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] {} /Contents 4 0 R >>\nendobj\n", form_resources(xobjects)).as_bytes(),
    );
    data.extend_from_slice(
        format!("4 0 obj\n<< /Length {} >>\nstream\n", content.len()).as_bytes(),
    );
    data.extend_from_slice(content);
    data.extend_from_slice(b"\nendstream\nendobj\n");
    data.extend_from_slice(format!("5 0 obj\n{HELVETICA_WIN_ANSI}\nendobj\n").as_bytes());
    for (index, body) in extra.iter().enumerate() {
        data.extend_from_slice(format!("{} 0 obj\n", index + 6).as_bytes());
        data.extend_from_slice(body);
        data.extend_from_slice(b"\nendobj\n");
    }
    data.extend_from_slice(b"xref\n0 1\n0000000000 65535 f \ntrailer\n<< /Size 20 /Root 1 0 R >>\nstartxref\n0\n%%EOF\n");
    data
}

pub(super) fn one_form_pdf(content: &str, form_dict: &str, form_content: &str) -> Vec<u8> {
    form_pdf(
        "",
        "/Fm1 6 0 R",
        content.as_bytes(),
        &[form_object(form_dict, form_content.as_bytes())],
    )
}

pub(super) fn timed_control() -> WorkControl {
    WorkControl::with_timeout(
        crate::document_security::CancellationToken::new(),
        std::time::Duration::from_secs(20),
    )
}

pub(super) fn form_document(data: &[u8]) -> Document {
    parse_pdf(data, &ProcessingLimits::default(), &timed_control())
        .expect("form PDF converts")
        .document
}

pub(super) const HELVETICA: &str = "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>";

pub(super) fn page_order(report: &PdfImportReport, page: usize) -> Vec<String> {
    let DocumentPageContent::Semantic(elements) = &report.document.pages[page].content else {
        panic!("page is not semantic");
    };
    elements
        .iter()
        .enumerate()
        .map(|(index, element)| {
            assert_eq!(element.reading_order as usize, index);
            match &element.content {
                PageElementContent::Paragraph(paragraph) => paragraph
                    .runs
                    .iter()
                    .map(|run| run.text.as_str())
                    .collect::<String>(),
                PageElementContent::Table(_) => "table".to_owned(),
                PageElementContent::Image(_) => format!(
                    "image@{},{}",
                    element.bounds.x_emu / 12700,
                    element.bounds.y_emu / 12700
                ),
            }
        })
        .collect()
}

pub(super) fn line(x: i32, y: i32, text: &str) -> String {
    format!("BT /F1 12 Tf {x} {y} Td ({text}) Tj ET ")
}

pub(super) fn spacing_pdf(state: &str, show: &str, x: f64, y: f64) -> Vec<u8> {
    let content = format!(
        "BT /F1 12 Tf {state} 1 0 0 1 72 700 Tm {show} 1 0 0 1 {x:.3} {y} Tm (World) Tj ET"
    );
    font_pdf(&content, &[HELVETICA])
}

pub(super) fn assert_spacing_end(state: &str, show: &str, first: &str, end: f64, y: f64) {
    let joined = converts(&spacing_pdf(state, show, 72.0 + end, y));
    assert!(
        joined.contains(&format!("\"{first}World\"")),
        "{state} {show}\n{joined}"
    );
    let spaced = converts(&spacing_pdf(state, show, 72.0 + end + 2.4, y));
    assert!(
        spaced.contains(&format!("\"{first} World\"")),
        "{state} {show}\n{spaced}"
    );
}

pub(super) fn note(y: i32, text: &str) -> String {
    format!(" BT /F1 12 Tf 72 {y} Td ({text}) Tj ET")
}

pub(super) fn page_text(data: &[u8]) -> String {
    let report = parse_pdf(data, &ProcessingLimits::default(), &WorkControl::default())
        .expect("the page converts");
    page_order(&report, 0).join("\n")
}

pub(super) fn object_pdf(page: &str, objects: &[(u32, &str)]) -> Vec<u8> {
    let mut data = b"%PDF-1.4\n".to_vec();
    data.extend_from_slice(b"1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n");
    data.extend_from_slice(b"2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n");
    data.extend_from_slice(
        format!("3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 4 0 R >> >> {page} >>\nendobj\n").as_bytes(),
    );
    data.extend_from_slice(
        b"4 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>\nendobj\n",
    );
    for (number, body) in objects {
        data.extend_from_slice(format!("{number} 0 obj\n{body}\nendobj\n").as_bytes());
    }
    data.extend_from_slice(b"trailer\n<< /Size 20 /Root 1 0 R >>\n%%EOF\n");
    data
}

pub(super) fn stream_object(content: &str) -> String {
    format!(
        "<< /Length {} >>\nstream\n{content}\nendstream",
        content.len()
    )
}

pub(super) fn size_zero_pdf(content: &str) -> Vec<u8> {
    object_pdf("/Contents 5 0 R", &[(5, stream_object(content).as_str())])
}

pub(super) const ONE_BYTE_CODES: &str = "1 begincodespacerange\n<00> <FF>\nendcodespacerange";

pub(super) const TWO_BYTE_CODES: &str = "1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange";

pub(super) fn cmap(codespace: &str, body: &str) -> String {
    stream_object(&format!(
        "/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n{codespace}\n{body}\nendcmap\nend\nend"
    ))
}

pub(super) fn smallest_passing(passes: impl Fn(u64) -> bool) -> u64 {
    let (mut low, mut high) = (0, 64_000_000);
    while low < high {
        let middle = (low + high) / 2;
        if passes(middle) {
            high = middle;
        } else {
            low = middle + 1;
        }
    }
    low
}

pub(super) fn retained_needed(data: &[u8]) -> u64 {
    smallest_passing(|limit| {
        let mut limits = ProcessingLimits::default();
        limits.pdf.max_retained_bytes = limit;
        document_text(data, &limits).is_ok()
    })
}

pub(super) fn page_lines(content: &str) -> Vec<String> {
    let data = font_pdf(content, &[HELVETICA]);
    let report = parse_pdf(&data, &ProcessingLimits::default(), &WorkControl::default())
        .expect("the page converts");
    page_order(&report, 0)
}
