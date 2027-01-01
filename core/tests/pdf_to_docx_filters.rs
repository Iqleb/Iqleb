use std::fs;
use std::path::PathBuf;

use iqleb_core::rich_content::{pdf_to_docx, read_docx, PdfToDocxError};
use iqleb_core::ConversionCancellation;
use tempfile::TempDir;

use super::pdf_to_docx_support::{image_xobject, output, pdf_from_objects, stream, valid_jpeg};

pub(super) fn ascii85_encode(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    for chunk in data.chunks(4) {
        let mut value = chunk.iter().fold(0u32, |acc, b| acc << 8 | u32::from(*b));
        value <<= 8 * (4 - chunk.len());
        let mut digits = [0u8; 5];
        for digit in digits.iter_mut().rev() {
            *digit = (value % 85) as u8 + b'!';
            value /= 85;
        }
        out.extend_from_slice(&digits[..chunk.len() + 1]);
    }
    out.extend_from_slice(b"~>");
    out
}

pub(super) fn hex_encode(data: &[u8]) -> Vec<u8> {
    let mut out: Vec<u8> = data
        .iter()
        .flat_map(|b| format!("{b:02x}").into_bytes())
        .collect();
    out.push(b'>');
    out
}

fn write_filtered_image_pdf(
    directory: &TempDir,
    name: &str,
    filter: &str,
    data: &[u8],
    with_text: bool,
) -> PathBuf {
    let content = if with_text {
        "BT /F1 12 Tf 72 720 Td (caption) Tj ET q 100 0 0 100 72 500 cm /Im1 Do Q"
    } else {
        "q 612 0 0 792 0 0 cm /Im1 Do Q"
    };
    let objects = [
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /XObject << /Im1 5 0 R >> >> /Contents 4 0 R >>".to_vec(),
        stream(content).into_bytes(),
        image_xobject(filter, data),
    ];
    let path = output(directory, name);
    fs::write(&path, pdf_from_objects("1.7", &objects)).expect("write filtered image PDF fixture");
    path
}

fn convert_filtered_image(
    directory: &TempDir,
    name: &str,
    filter: &str,
    data: &[u8],
    with_text: bool,
) -> Result<(iqleb_core::rich_content::Document, Vec<String>), PdfToDocxError> {
    let source = write_filtered_image_pdf(directory, name, filter, data, with_text);
    let destination = output(directory, &format!("{name}.docx"));
    let report = pdf_to_docx(&source, &destination, &ConversionCancellation::new())?;
    let messages = report
        .diagnostics
        .iter()
        .map(|diagnostic| diagnostic.message.clone())
        .collect();
    Ok((
        read_docx(&destination).expect("DOCX reopens").document,
        messages,
    ))
}

#[test]
fn a_jpeg_behind_ascii_filters_is_embedded_like_a_bare_dct_image() {
    let directory = tempfile::tempdir().unwrap();
    let jpeg = valid_jpeg();
    let a85 = ascii85_encode(&jpeg);
    let hex = hex_encode(&jpeg);
    let both = ascii85_encode(&hex);
    let cases: [(&str, &str, &[u8]); 4] = [
        ("bare", "/DCTDecode", &jpeg),
        ("a85", "[/ASCII85Decode /DCTDecode]", &a85),
        ("hex", "[/ASCIIHexDecode /DCTDecode]", &hex),
        (
            "a85-hex",
            "[/ASCII85Decode /ASCIIHexDecode /DCTDecode]",
            &both,
        ),
    ];
    for with_text in [true, false] {
        let mut reference = None;
        for (name, filter, data) in cases {
            let (document, messages) =
                convert_filtered_image(&directory, name, filter, data, with_text).unwrap();
            assert_eq!(document.media.len(), 1, "{name} {with_text}");
            assert_eq!(
                document.media.values().next().unwrap().bytes,
                jpeg,
                "{name} {with_text}"
            );
            assert!(
                messages.iter().all(|message| !message.contains("omitted")),
                "{name}: {messages:?}"
            );
            let blocks = format!("{:?}", document.sections[0].blocks.len());
            assert_eq!(
                reference.get_or_insert(blocks.clone()),
                &blocks,
                "{name} {with_text}"
            );
        }
    }
}

#[test]
fn a_jpeg_behind_ascii_filters_with_decode_parameters_is_embedded() {
    let directory = tempfile::tempdir().unwrap();
    let jpeg = valid_jpeg();
    let (document, _) = convert_filtered_image(
        &directory,
        "parms",
        "[/ASCII85Decode /DCTDecode] /DecodeParms [null << /ColorTransform 0 >>]",
        &ascii85_encode(&jpeg),
        true,
    )
    .unwrap();
    assert_eq!(document.media.values().next().unwrap().bytes, jpeg);
}

#[test]
fn an_image_whose_chain_ends_in_another_filter_is_omitted_with_a_warning_naming_it() {
    let directory = tempfile::tempdir().unwrap();
    for (filter, expected) in [
        ("/FlateDecode", "FlateDecode"),
        (
            "[/ASCII85Decode /FlateDecode]",
            "ASCII85Decode + FlateDecode",
        ),
        ("[/ASCIIHexDecode /LZWDecode]", "ASCIIHexDecode + LZWDecode"),
        ("[/DCTDecode /ASCII85Decode]", "DCTDecode + ASCII85Decode"),
    ] {
        let (document, messages) =
            convert_filtered_image(&directory, "other", filter, b"abc~>", true).unwrap();
        assert!(document.media.is_empty(), "{filter}");
        assert!(
            messages
                .iter()
                .any(|message| message.contains(expected) && message.contains("omitted")),
            "{filter}: {messages:?}"
        );
    }
}

#[test]
fn an_invalid_ascii_stage_before_dct_omits_the_image_with_a_warning_naming_the_filter() {
    let directory = tempfile::tempdir().unwrap();
    let jpeg = valid_jpeg();
    let mut bad85 = ascii85_encode(&jpeg);
    bad85.insert(3, b'v');
    let mut bad_hex = hex_encode(&jpeg);
    bad_hex.insert(3, b'g');
    let missing_terminator = ascii85_encode(&jpeg)[..20].to_vec();
    for (filter, data, expected) in [
        ("[/ASCII85Decode /DCTDecode]", bad85, "ASCII85Decode"),
        ("[/ASCIIHexDecode /DCTDecode]", bad_hex, "ASCIIHexDecode"),
        (
            "[/ASCII85Decode /DCTDecode]",
            missing_terminator,
            "ASCII85Decode",
        ),
    ] {
        let (document, messages) =
            convert_filtered_image(&directory, "invalid", filter, &data, true).unwrap();
        assert!(document.media.is_empty(), "{filter}");
        assert!(
            messages
                .iter()
                .any(|message| message.contains(expected) && message.contains("omitted")),
            "{filter}: {messages:?}"
        );
    }
}

#[test]
fn a_scan_page_whose_only_image_has_an_invalid_ascii_stage_refuses() {
    let directory = tempfile::tempdir().unwrap();
    let mut data = ascii85_encode(&valid_jpeg());
    data.insert(3, b'v');
    let error = convert_filtered_image(
        &directory,
        "scan",
        "[/ASCII85Decode /DCTDecode]",
        &data,
        false,
    )
    .expect_err("nothing on the page could be kept");
    assert!(error.to_string().contains("page 1"), "{error}");
}

#[test]
fn hostile_ascii_stages_before_dct_return_quickly() {
    let directory = tempfile::tempdir().unwrap();
    let mut zeros = vec![b'z'; 1 << 20];
    zeros.extend_from_slice(b"~>");
    let mut hex = vec![b'0'; 40_000_000];
    hex.push(b'>');
    for (filter, data) in [
        ("[/ASCII85Decode /DCTDecode]", zeros),
        ("[/ASCIIHexDecode /DCTDecode]", hex),
    ] {
        let started = std::time::Instant::now();
        let result = convert_filtered_image(&directory, "hostile", filter, &data, true);
        assert!(started.elapsed() < std::time::Duration::from_secs(20));
        assert!(result.is_err(), "{filter}");
    }
}
