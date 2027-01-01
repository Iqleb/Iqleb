use super::*;

pub(super) const OBJECT_STREAM: u32 = 6;
pub(super) const XREF_STREAM: u32 = 7;

pub(super) fn tree_members() -> Vec<(u32, String)> {
    vec![
        (1, "<< /Type /Catalog /Pages 2 0 R >>".to_owned()),
        (2, "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned()),
        (
            3,
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 5 0 R >> >> /Contents 4 0 R >>".to_owned(),
        ),
        (
            5,
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
        ),
    ]
}

pub(super) fn content_stream_object(number: u32, text: &str) -> Vec<u8> {
    let content = format!("BT /F1 12 Tf 72 720 Td ({text}) Tj ET");
    stream_object_with(number, "", content.as_bytes())
}

pub(super) fn plain_pdf(text: &str) -> Vec<u8> {
    let mut data = b"%PDF-1.4\n".to_vec();
    for (number, body) in tree_members() {
        data.extend_from_slice(format!("{number} 0 obj\n{body}\nendobj\n").as_bytes());
    }
    data.extend_from_slice(&content_stream_object(4, text));
    data.extend_from_slice(b"xref\n0 1\n0000000000 65535 f \ntrailer\n<< /Size 8 /Root 1 0 R >>\nstartxref\n0\n%%EOF\n");
    data
}

pub(super) fn stream_object_with(number: u32, dictionary: &str, data: &[u8]) -> Vec<u8> {
    let mut object = format!(
        "{number} 0 obj\n<< {dictionary} /Length {} >>\nstream\n",
        data.len()
    )
    .into_bytes();
    object.extend_from_slice(data);
    object.extend_from_slice(b"\nendstream\nendobj\n");
    object
}

pub(super) fn pack(members: &[(u32, String)]) -> (usize, Vec<u8>) {
    let mut header = String::new();
    let mut bodies = Vec::new();
    for (number, body) in members {
        header.push_str(&format!("{number} {} ", bodies.len()));
        bodies.extend_from_slice(body.as_bytes());
        bodies.push(b'\n');
    }
    let first = header.len();
    let mut data = header.into_bytes();
    data.extend_from_slice(&bodies);
    (first, data)
}

pub(super) fn object_stream(number: u32, members: &[(u32, String)], flated: bool) -> Vec<u8> {
    let (first, data) = pack(members);
    let dictionary = format!("/Type /ObjStm /N {} /First {first}", members.len());
    framed_object_stream(number, &dictionary, &data, flated)
}

pub(super) fn framed_object_stream(
    number: u32,
    dictionary: &str,
    data: &[u8],
    flated: bool,
) -> Vec<u8> {
    if flated {
        stream_object_with(
            number,
            &format!("{dictionary} /Filter /FlateDecode"),
            &flate(data),
        )
    } else {
        stream_object_with(number, dictionary, data)
    }
}

pub(super) fn xref_entries(compressed: &[(u32, u32, u32)]) -> Vec<[u64; 3]> {
    let mut entries = vec![[1, 0, 0]; 8];
    entries[0] = [0, 0, 65535];
    for (number, stream, index) in compressed {
        entries[*number as usize] = [2, u64::from(*stream), u64::from(*index)];
    }
    entries
}

pub(super) fn extra_members(first: u32, count: u32) -> (Vec<(u32, String)>, Vec<[u64; 3]>) {
    let mut members = tree_members();
    let mut entries = xref_entries(&tree_compressed());
    entries.resize((first + count) as usize, [0, 0, 0]);
    for index in 0..count {
        members.push((first + index, "<< >>".to_owned()));
        entries[(first + index) as usize] = [2, u64::from(OBJECT_STREAM), u64::from(4 + index)];
    }
    (members, entries)
}

pub(super) fn xref_rows(widths: [usize; 3], entries: &[[u64; 3]], predictor: bool) -> Vec<u8> {
    let mut data = Vec::new();
    let mut previous = vec![0u8; widths.iter().sum()];
    for entry in entries {
        let mut row = Vec::new();
        for (value, width) in entry.iter().zip(widths) {
            row.extend_from_slice(&value.to_be_bytes()[8 - width..]);
        }
        if predictor {
            data.push(2);
            data.extend(
                row.iter()
                    .zip(&previous)
                    .map(|(byte, above)| byte.wrapping_sub(*above)),
            );
            previous = row;
        } else {
            data.extend_from_slice(&row);
        }
    }
    data
}

pub(super) fn xref_stream(number: u32, entries: &[[u64; 3]], flated: bool, extra: &str) -> Vec<u8> {
    let data = xref_rows([1, 3, 3], entries, false);
    let dictionary = format!(
        "/Type /XRef /Size {} /W [1 3 3] /Root 1 0 R {extra}",
        entries.len()
    );
    framed_object_stream(number, &dictionary, &data, flated)
}

pub(super) fn assemble(
    text: &str,
    object_stream: &[u8],
    entries: &[[u64; 3]],
    flated_xref: bool,
    extra: &str,
) -> Vec<u8> {
    let mut data = b"%PDF-1.5\n".to_vec();
    data.extend_from_slice(&content_stream_object(4, text));
    data.extend_from_slice(object_stream);
    let xref = data.len();
    data.extend_from_slice(&xref_stream(XREF_STREAM, entries, flated_xref, extra));
    data.extend_from_slice(format!("startxref\n{xref}\n%%EOF\n").as_bytes());
    data
}

pub(super) fn tree_compressed() -> Vec<(u32, u32, u32)> {
    vec![
        (1, OBJECT_STREAM, 0),
        (2, OBJECT_STREAM, 1),
        (3, OBJECT_STREAM, 2),
        (5, OBJECT_STREAM, 3),
    ]
}

pub(super) fn compressed_pdf(text: &str, flated: bool) -> Vec<u8> {
    assemble(
        text,
        &object_stream(OBJECT_STREAM, &tree_members(), flated),
        &xref_entries(&tree_compressed()),
        flated,
        "",
    )
}

pub(super) fn compressed_with(
    members: &[(u32, String)],
    compressed: &[(u32, u32, u32)],
) -> Vec<u8> {
    assemble(
        "Hello",
        &object_stream(OBJECT_STREAM, members, false),
        &xref_entries(compressed),
        false,
        "",
    )
}

pub(super) fn refused(data: &[u8]) -> SafetyError {
    parse_pdf(data, &ProcessingLimits::default(), &WorkControl::default())
        .expect_err("the file must be refused")
}

pub(super) fn refused_with(data: &[u8], sentence: &str) {
    refused_as(data, SafetyCode::Malformed, sentence);
}

pub(super) fn refused_as(data: &[u8], code: SafetyCode, sentence: &str) {
    let error = refused(data);
    assert_eq!(error.code(), code, "{}", error.detail());
    assert!(
        error.detail().contains(sentence),
        "{sentence:?} not in {:?}",
        error.detail()
    );
}

pub(super) fn xref_stream_raw(
    number: u32,
    widths: [usize; 3],
    index: &[(u64, u64)],
    entries: &[[u64; 3]],
    predictor: bool,
) -> Vec<u8> {
    let data = xref_rows(widths, entries, predictor);
    let width: usize = widths.iter().sum();
    let size: u64 = index
        .iter()
        .map(|(start, count)| start + count)
        .max()
        .unwrap_or(0);
    let index_text: Vec<String> = index
        .iter()
        .map(|(start, count)| format!("{start} {count}"))
        .collect();
    let mut dictionary = format!(
        "/Type /XRef /Size {size} /W [{} {} {}] /Index [{}] /Root 1 0 R",
        widths[0],
        widths[1],
        widths[2],
        index_text.join(" ")
    );
    if predictor {
        dictionary.push_str(&format!(
            " /DecodeParms << /Predictor 12 /Columns {width} >>"
        ));
    }
    framed_object_stream(number, &dictionary, &data, predictor)
}

pub(super) fn assemble_with_xref(text: &str, object_streams: &[u8], xref: &[u8]) -> Vec<u8> {
    let mut data = b"%PDF-1.5\n".to_vec();
    data.extend_from_slice(&content_stream_object(4, text));
    data.extend_from_slice(object_streams);
    let at = data.len();
    data.extend_from_slice(xref);
    data.extend_from_slice(format!("startxref\n{at}\n%%EOF\n").as_bytes());
    data
}
