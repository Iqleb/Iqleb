use super::pdf_to_docx_support::{font_pdf_to_docx, stream};

const LIBREOFFICE_FONT: &str = "<< /Type /Font /Subtype /TrueType /BaseFont /BAAAAA+LiberationSerif /FirstChar 0 /LastChar 8 /Widths [500 722 444 500 500 333 722 500 389] /FontDescriptor 7 0 R /ToUnicode 6 0 R >>";
const LIBREOFFICE_DESCRIPTOR: &str = "<< /Type /FontDescriptor /FontName /BAAAAA+LiberationSerif /Flags 4 /FontBBox [0 0 1000 1000] /ItalicAngle 0 /Ascent 891 /Descent -216 /CapHeight 662 /StemV 80 >>";
const LIBREOFFICE_MAP: &str = "/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n/CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\n/CMapName /Adobe-Identity-UCS def\n/CMapType 2 def\n1 begincodespacerange\n<00> <FF>\nendcodespacerange\n8 beginbfchar\n<01> <0048>\n<02> <0065>\n<03> <006C>\n<04> <006F>\n<05> <0057>\n<06> <0072>\n<07> <0064>\n<08> <0020>\nendbfchar\nendcmap\nCMapName currentdict /CMap defineresource pop\nend\nend";

fn convert(content: &str, objects: &[String]) -> Result<String, String> {
    font_pdf_to_docx("/MediaBox [0 0 595.275 841.861]", content, objects)
}

fn libreoffice_objects() -> Vec<String> {
    vec![
        LIBREOFFICE_FONT.to_owned(),
        stream(LIBREOFFICE_MAP),
        LIBREOFFICE_DESCRIPTOR.to_owned(),
    ]
}

#[test]
fn a_libreoffice_two_line_page_with_tags_hex_strings_and_a_map_converts() {
    let content = "0.1 w\n/Artifact BMC\nq 0 0.028 595.275 841.861 re\nW* n\nEMC\n/Standard<</MCID 0>>BDC\nq 0 0 0 rg\nBT\n56.8 776.839 Td /F1 10 Tf<01020303 04>Tj\nET\nQ\nEMC\n/Standard<</MCID 1>>BDC\nq 0 0 0 rg\nBT\n56.8 764.339 Td /F1 10 Tf[<05>-9<04>-9<06>-9<03>-9<07>]TJ\nET\nQ\nEMC\n";
    let xml = convert(content, &libreoffice_objects()).expect("LibreOffice output converts");
    let hello = xml.find("Hello").expect("first line");
    let world = xml.find("World").expect("second line");
    assert!(hello < world, "{xml}");
}

#[test]
fn a_hex_string_in_an_embedded_font_without_encoding_or_map_names_the_font() {
    let font = "<< /Type /Font /Subtype /TrueType /BaseFont /BAAAAA+LiberationSerif /FirstChar 0 /LastChar 1 /Widths [500 500] >>".to_owned();
    let message = convert("BT /F1 10 Tf 56.8 776.839 Td <0102> Tj ET", &[font])
        .expect_err("glyph ids without a map refuse");
    assert!(
        message.contains("LiberationSerif") && message.contains("hex string"),
        "{message}"
    );
    assert!(
        !message.contains("outside the bounded PDF-1 subset"),
        "{message}"
    );
}

#[test]
fn a_standard_font_with_a_win_ansi_encoding_reads_hex_bytes_like_literal_bytes() {
    let font = "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>"
        .to_owned();
    let xml = convert(
        "BT /F1 12 Tf 72 700 Td <48656c6c6f20776f726c64> Tj ET",
        &[font],
    )
    .expect("hex bytes convert");
    assert!(xml.contains("Hello world"), "{xml}");
}

#[test]
fn a_type0_identity_h_font_with_a_two_byte_map_converts() {
    let map = "begincmap\n1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n2 beginbfchar\n<0001> <0048>\n<0002> <0069>\nendbfchar\nendcmap";
    let objects = [
        "<< /Type /Font /Subtype /Type0 /BaseFont /ABCDEF+Calibri /Encoding /Identity-H /DescendantFonts [7 0 R] /ToUnicode 6 0 R >>".to_owned(),
        stream(map),
        "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /ABCDEF+Calibri /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /DW 1000 /W [1 [600 300]] >>".to_owned(),
    ];
    let xml = convert("BT /F1 12 Tf 72 700 Td <00010002> Tj ET", &objects)
        .expect("Identity-H with a map converts");
    assert!(xml.contains("Hi"), "{xml}");
}

#[test]
fn vertical_and_predefined_composite_encodings_stay_refused() {
    for encoding in ["/Identity-V", "/UniJIS-UCS2-H"] {
        let objects = [
            format!("<< /Type /Font /Subtype /Type0 /BaseFont /ABCDEF+Mincho /Encoding {encoding} /DescendantFonts [7 0 R] /ToUnicode 6 0 R >>"),
            stream("begincmap\nendcmap"),
            "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /ABCDEF+Mincho >>".to_owned(),
        ];
        let message =
            convert("BT /F1 12 Tf 72 700 Td <0001> Tj ET", &objects).expect_err("refused");
        assert!(
            message.contains("Type0 composite font") && message.contains(encoding),
            "{encoding}: {message}"
        );
    }
}
