use super::test_support::*;
use super::*;

const FILTER_PROGRAM: &str = "BT /F1 12 Tf 72 720 Td (Filter test) Tj ET";

fn ascii85(data: &[u8]) -> Vec<u8> {
    let mut body = Vec::new();
    for chunk in data.chunks(4) {
        let mut value = chunk
            .iter()
            .fold(0u32, |acc, byte| acc << 8 | u32::from(*byte));
        value <<= 8 * (4 - chunk.len());
        if chunk.len() == 4 && value == 0 {
            body.push(b'z');
            continue;
        }
        let mut digits = [0u8; 5];
        for digit in digits.iter_mut().rev() {
            *digit = (value % 85) as u8 + b'!';
            value /= 85;
        }
        body.extend_from_slice(&digits[..chunk.len() + 1]);
    }
    let mut out = body.chunks(10).collect::<Vec<_>>().join(&b"\r\n"[..]);
    out.extend_from_slice(b"~>");
    out
}

fn ascii_hex(data: &[u8]) -> Vec<u8> {
    let mut out: Vec<u8> = data
        .iter()
        .flat_map(|byte| format!("{byte:02x}").into_bytes())
        .collect();
    out.push(b'>');
    out
}

fn chain_pdf(filters: &[&str], program: &[u8]) -> Vec<u8> {
    let encoded = filters
        .iter()
        .rev()
        .fold(program.to_vec(), |data, name| match *name {
            "/ASCII85Decode" => ascii85(&data),
            "/ASCIIHexDecode" => ascii_hex(&data),
            _ => flate(&data),
        });
    filtered_pdf(&format!("[{}]", filters.join(" ")), &encoded)
}

#[test]
fn ascii_filter_chains_read_like_a_plain_stream() {
    let chains: [&[&str]; 8] = [
        &["/ASCII85Decode"],
        &["/ASCIIHexDecode"],
        &["/ASCII85Decode", "/FlateDecode"],
        &["/ASCIIHexDecode", "/FlateDecode"],
        &["/FlateDecode", "/ASCII85Decode"],
        &["/FlateDecode", "/ASCIIHexDecode"],
        &["/ASCII85Decode", "/ASCIIHexDecode", "/FlateDecode"],
        &["/ASCIIHexDecode", "/FlateDecode", "/ASCII85Decode"],
    ];
    for chain in chains {
        let data = chain_pdf(chain, FILTER_PROGRAM.as_bytes());
        let text = document_text(&data, &ProcessingLimits::default())
            .unwrap_or_else(|error| panic!("{chain:?}: {error:?}"));
        assert!(text.contains("Filter test"), "{chain:?}: {text}");
    }
    let single = filtered_pdf("/ASCII85Decode", &ascii85(FILTER_PROGRAM.as_bytes()));
    let text = document_text(&single, &ProcessingLimits::default()).unwrap();
    assert!(text.contains("Filter test"), "{text}");
}

#[test]
fn ascii85_reads_every_final_group_length_and_the_zero_shortcut() {
    for extra in 0..8 {
        let program = format!(
            "BT /F1 12 Tf 72 720 Td (\0\0\0\0{}) Tj ET",
            "a".repeat(extra)
        );
        let encoded = ascii85(program.as_bytes());
        assert!(encoded.contains(&b'z'));
        let data = filtered_pdf("/ASCII85Decode", &encoded);
        let text = document_text(&data, &ProcessingLimits::default())
            .unwrap_or_else(|error| panic!("{extra}: {error:?}"));
        assert!(text.contains(&"a".repeat(extra)), "{extra}: {text}");
        assert!(text.contains("4 occurrences of U+0000"), "{extra}: {text}");
    }
}

fn odd_final_digit_hex(bytes: &[u8]) -> Vec<u8> {
    let mut encoded = ascii_hex(bytes);
    encoded.truncate(encoded.len() - 2);
    encoded.push(b'>');
    encoded.chunks(6).collect::<Vec<_>>().join(&b" \n\t"[..])
}

#[test]
fn ascii_hex_pads_an_odd_final_digit_and_ignores_whitespace() {
    let padded = filtered_pdf(
        "/ASCIIHexDecode",
        &odd_final_digit_hex(b"BT /F1 12 Tf 72 720 Td (padded) Tj "),
    );
    let text = document_text(&padded, &ProcessingLimits::default()).unwrap();
    assert!(text.contains("padded"), "{text}");

    let program = (0..)
        .map(|n| format!("{FILTER_PROGRAM} {n}"))
        .find(|program| {
            let deflated = flate(program.as_bytes());
            deflated[deflated.len() - 5] & 0x0f == 0
        })
        .unwrap();
    let mut deflated = flate(program.as_bytes());
    deflated.truncate(deflated.len() - 4);
    let kept = filtered_pdf(
        "[/ASCIIHexDecode /FlateDecode]",
        &odd_final_digit_hex(&deflated),
    );
    let text = document_text(&kept, &ProcessingLimits::default()).unwrap();
    assert!(text.contains("Filter test"), "{text}");
}

#[test]
fn malformed_ascii_streams_are_refused() {
    let valid85 = ascii85(FILTER_PROGRAM.as_bytes());
    let unterminated85 = valid85[..valid85.len() - 2].to_vec();
    let mut invalid85 = valid85.clone();
    invalid85[3] = b'v';
    let cases: [(&str, Vec<u8>); 11] = [
        ("/ASCII85Decode", unterminated85),
        ("/ASCII85Decode", invalid85),
        ("/ASCII85Decode", b"uuuuu~>".to_vec()),
        ("/ASCII85Decode", b"s8W-\"~>".to_vec()),
        ("/ASCII85Decode", b"!~>".to_vec()),
        ("/ASCII85Decode", b"9jqoz~>".to_vec()),
        ("/ASCII85Decode", b"<~87cURDZ~>".to_vec()),
        ("/ASCII85Decode", b"~".to_vec()),
        ("/ASCIIHexDecode", b"4142".to_vec()),
        ("/ASCIIHexDecode", b"41g2>".to_vec()),
        ("/ASCII85Decode", Vec::new()),
    ];
    for (filter, bytes) in cases {
        let error =
            document_text(&filtered_pdf(filter, &bytes), &ProcessingLimits::default()).unwrap_err();
        assert_eq!(
            error.code(),
            SafetyCode::UnsupportedContent,
            "{filter} {bytes:?}"
        );
    }
}

#[test]
fn unsupported_filters_are_named() {
    for name in [
        "LZWDecode",
        "RunLengthDecode",
        "CCITTFaxDecode",
        "DCTDecode",
        "JBIG2Decode",
        "Crypt",
    ] {
        for filter in [format!("/{name}"), format!("[/ASCIIHexDecode /{name}]")] {
            let error = document_text(
                &filtered_pdf(&filter, &ascii_hex(b"data")),
                &ProcessingLimits::default(),
            )
            .unwrap_err();
            assert_eq!(error.code(), SafetyCode::UnsupportedContent, "{filter}");
            assert!(
                error.detail().contains(name),
                "{filter}: {}",
                error.detail()
            );
        }
    }
}

#[test]
fn ascii_decoders_stay_inside_the_decoded_size_budget() {
    let mut limits = ProcessingLimits::default();
    limits.pdf.max_stream_bytes = 1024;
    let zeros = [b"z".repeat(10_000), b"~>".to_vec()].concat();
    let error = document_text(&filtered_pdf("/ASCII85Decode", &zeros), &limits).unwrap_err();
    assert_eq!(error.code(), SafetyCode::LimitExceeded);
    let mut limits = ProcessingLimits::default();
    limits.pdf.max_all_stream_bytes = 1024;
    let error = document_text(&filtered_pdf("/ASCII85Decode", &zeros), &limits).unwrap_err();
    assert_eq!(error.code(), SafetyCode::LimitExceeded);
    let hex = ascii_hex(&vec![b' '; 10_000]);
    let mut limits = ProcessingLimits::default();
    limits.pdf.max_stream_bytes = 1024;
    let error = document_text(&filtered_pdf("/ASCIIHexDecode", &hex), &limits).unwrap_err();
    assert_eq!(error.code(), SafetyCode::LimitExceeded);
}

#[test]
fn filter_chains_are_capped() {
    let at_cap = vec!["/ASCII85Decode"; 4];
    let text = document_text(
        &chain_pdf(&at_cap, FILTER_PROGRAM.as_bytes()),
        &ProcessingLimits::default(),
    )
    .unwrap();
    assert!(text.contains("Filter test"), "{text}");
    let over = format!("[{}]", ["/ASCII85Decode"; 5].join(" "));
    let error =
        document_text(&filtered_pdf(&over, b"~>"), &ProcessingLimits::default()).unwrap_err();
    assert_eq!(error.code(), SafetyCode::LimitExceeded);
}

fn zlib_variant(program: &[u8], trailer: &[u8]) -> Vec<u8> {
    let encoded = flate(program);
    [&encoded[..encoded.len() - 4], trailer].concat()
}

fn flate_refusal(data: &[u8], limits: &ProcessingLimits) -> (SafetyCode, String) {
    let error = document_text(data, limits).unwrap_err();
    (error.code(), error.to_string())
}

#[test]
fn a_flate_stream_with_a_missing_or_wrong_checksum_is_decoded() {
    let program = FILTER_PROGRAM.as_bytes();
    let valid = flate(program);
    let good = valid[valid.len() - 4..].to_vec();
    let mut off_by_one = good.clone();
    off_by_one[3] ^= 1;
    for trailer in [
        &good[..],
        b"",
        &good[..1],
        &good[..2],
        &good[..3],
        &[0; 4],
        &off_by_one,
        &[good.clone(), b"garbage".to_vec()].concat(),
    ] {
        let data = filtered_pdf("/FlateDecode", &zlib_variant(program, trailer));
        let text = document_text(&data, &ProcessingLimits::default())
            .unwrap_or_else(|error| panic!("{trailer:?}: {error:?}"));
        assert!(text.contains("Filter test"), "{trailer:?}: {text}");
    }
}

#[test]
fn a_flate_stream_that_is_not_complete_deflate_data_is_refused() {
    let program = FILTER_PROGRAM.as_bytes();
    let valid = flate(program);
    let message = "Flate content stream could not be decoded";
    let mut bad_check = valid.clone();
    bad_check[1] ^= 1;
    let dictionary = [&[0x78, 0xBB][..], &valid[2..]].concat();
    let mut invalid_block = valid.clone();
    invalid_block[2] |= 0b110;
    let cases = [
        ("one byte", valid[..1].to_vec()),
        ("bad header check", bad_check),
        ("dictionary", dictionary),
        ("invalid block", invalid_block),
        ("not zlib", b"not zlib at all".to_vec()),
    ];
    for (name, encoded) in cases {
        let error = document_text(
            &filtered_pdf("/FlateDecode", &encoded),
            &ProcessingLimits::default(),
        )
        .unwrap_err();
        assert_eq!(error.code(), SafetyCode::UnsupportedContent, "{name}");
        assert!(error.to_string().contains(message), "{name}: {error}");
    }
}

#[test]
fn an_empty_flate_stream_reads_as_empty_page_content() {
    let data = filtered_pdf("/FlateDecode", b"");
    let text = document_text(&data, &ProcessingLimits::default()).unwrap();
    assert!(text.contains("content: Semantic([])"), "{text}");
}

#[test]
fn a_bad_checksum_does_not_hide_the_decoded_size_budget() {
    let mut program = FILTER_PROGRAM.as_bytes().to_vec();
    program.extend(std::iter::repeat_n(b' ', 200_000));
    let mut limits = ProcessingLimits::default();
    limits.pdf.max_stream_bytes = 4096;
    let reference = flate_refusal(&filtered_pdf("/FlateDecode", &flate(&program)), &limits);
    assert_eq!(reference.0, SafetyCode::LimitExceeded);
    for trailer in [&b""[..], &[0; 4]] {
        let data = filtered_pdf("/FlateDecode", &zlib_variant(&program, trailer));
        assert_eq!(flate_refusal(&data, &limits), reference, "{trailer:?}");
    }
    limits.pdf.max_stream_bytes = ProcessingLimits::default().pdf.max_stream_bytes;
    limits.pdf.max_all_stream_bytes = 4096;
    let reference = flate_refusal(&filtered_pdf("/FlateDecode", &flate(&program)), &limits);
    let data = filtered_pdf("/FlateDecode", &zlib_variant(&program, b""));
    assert_eq!(flate_refusal(&data, &limits), reference);
}

fn framed_pdf(length: Option<i64>, content: &[u8], tail: &[u8]) -> Vec<u8> {
    let base = base_pdf("x");
    let old = content_object("x");
    let at = find_subslice(&base, &old).expect("content object");
    let entry = length.map_or(String::new(), |length| format!("/Length {length} "));
    let mut object = format!("4 0 obj\n<< {entry}>>\nstream\n").into_bytes();
    object.extend_from_slice(content);
    object.extend_from_slice(tail);
    object.extend_from_slice(b"endstream\nendobj\n");
    let mut out = base[..at].to_vec();
    out.extend_from_slice(&object);
    out.extend_from_slice(&base[at + old.len()..]);
    out
}

#[test]
fn endstream_frames_after_any_end_of_line_or_directly() {
    let program = FILTER_PROGRAM.as_bytes();
    let exact = program.len() as i64;
    let lengths = [
        None,
        Some(exact),
        Some(exact + 7),
        Some(exact - 3),
        Some(-5),
        Some(99_999_999_999),
    ];
    for tail in [&b""[..], b"\n", b"\r", b"\r\n", b" ", b"\n\n", b" \r\n"] {
        for length in lengths {
            let data = framed_pdf(length, program, tail);
            let text = document_text(&data, &ProcessingLimits::default())
                .unwrap_or_else(|error| panic!("{tail:?} {length:?}: {error:?}"));
            assert!(text.contains("Filter test"), "{tail:?} {length:?}: {text}");
        }
    }
    for tail in [&b""[..], b"\n", b"\r", b"\r\n"] {
        let encoded = flate(program);
        let data = filtered_pdf("/FlateDecode", &encoded);
        let at = find_subslice(&data, b"\nendstream").unwrap();
        let mut reframed = data[..at].to_vec();
        reframed.extend_from_slice(tail);
        reframed.extend_from_slice(&data[at + 1..]);
        let text = document_text(&reframed, &ProcessingLimits::default()).unwrap();
        assert!(text.contains("Filter test"), "{tail:?}: {text}");
    }
}

#[test]
fn a_valid_length_keeps_endstream_bytes_inside_the_data() {
    for inner in ["xendstreamy", "a\nendstream b", "a\r\nendstream b"] {
        let program = format!("BT /F1 12 Tf 72 720 Td ({inner}) Tj ET");
        let data = framed_pdf(Some(program.len() as i64), program.as_bytes(), b"\n");
        let text = document_text(&data, &ProcessingLimits::default())
            .unwrap_or_else(|error| panic!("{inner:?}: {error:?}"));
        assert!(text.contains("endstream"), "{inner:?}: {text}");
    }
}

#[test]
fn a_valid_length_keeps_a_payload_line_that_starts_with_endobj() {
    let program = "BT /F1 12 Tf 72 700 Td (visible) Tj ET\n% comment\nendobj\n% endstream\nendobj\nBT /F1 12 Tf 72 680 Td (after) Tj ET";
    let data = framed_pdf(Some(program.len() as i64), program.as_bytes(), b"\n");
    let text = document_text(&data, &ProcessingLimits::default()).unwrap();
    assert!(text.contains("visible"), "{text}");
    assert!(text.contains("after"), "{text}");
    let unframed = framed_pdf(None, program.as_bytes(), b"\n");
    let error = document_text(&unframed, &ProcessingLimits::default()).unwrap_err();
    assert!(
        error.detail().contains("no endstream"),
        "{}",
        error.detail()
    );
}

#[test]
fn an_unframed_stream_skips_an_endstream_that_does_not_precede_endobj() {
    let program = "BT /F1 12 Tf 72 700 Td (a endstream b) Tj ET";
    let data = framed_pdf(None, program.as_bytes(), b"\n");
    let text = document_text(&data, &ProcessingLimits::default()).unwrap();
    assert!(text.contains("a endstream b"), "{text}");
}

#[test]
fn a_stream_without_endstream_is_still_refused() {
    let base = base_pdf("x");
    let old = content_object("x");
    let at = find_subslice(&base, &old).expect("content object");
    for object in [
        &b"4 0 obj\n<< /Length 3 >>\nstream\nabc\nendobj\n"[..],
        b"4 0 obj\n<< >>\nstream\nabc",
        b"4 0 obj\n<< /Length 3 >>\nstream\nabcendstrea\nendobj\n",
    ] {
        let mut data = base[..at].to_vec();
        data.extend_from_slice(object);
        data.extend_from_slice(&base[at + old.len()..]);
        let error = document_text(&data, &ProcessingLimits::default()).unwrap_err();
        assert_eq!(error.code(), SafetyCode::UnsupportedContent, "{object:?}");
        assert!(
            error.detail().contains("no endstream"),
            "{}",
            error.detail()
        );
    }
}

#[test]
fn many_streams_with_nearby_endstream_markers_parse_in_linear_time() {
    for tail in ["Xendstream endobj\n", "endstream endobj\n"] {
        let mut data = b"%PDF-1.4\n".to_vec();
        for number in 1..=20_000 {
            data.extend_from_slice(format!("{number} 0 obj<<>>stream\n{tail}").as_bytes());
        }
        let control = WorkControl::with_timeout(
            crate::document_security::CancellationToken::new(),
            std::time::Duration::from_secs(2),
        );
        let error = parse_pdf(&data, &ProcessingLimits::default(), &control).unwrap_err();
        assert_ne!(error.code(), SafetyCode::TimedOut, "{tail:?}");
    }
}

fn predicted_program(columns: usize) -> Vec<u8> {
    let mut program = format!("{FILTER_PROGRAM} ").into_bytes();
    program.resize(program.len().div_ceil(columns) * columns, b' ');
    program
}

fn paeth(left: u8, up: u8, upper_left: u8) -> u8 {
    let estimate = i32::from(left) + i32::from(up) - i32::from(upper_left);
    let distances = [left, up, upper_left].map(|value| (estimate - i32::from(value)).abs());
    if distances[0] <= distances[1] && distances[0] <= distances[2] {
        left
    } else if distances[1] <= distances[2] {
        up
    } else {
        upper_left
    }
}

fn png_predicted(data: &[u8], columns: usize, bytes_per_pixel: usize, tags: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut previous = vec![0u8; columns];
    for (index, row) in data.chunks(columns).enumerate() {
        let tag = tags[index % tags.len()];
        out.push(tag);
        for (position, &byte) in row.iter().enumerate() {
            let left = if position >= bytes_per_pixel {
                row[position - bytes_per_pixel]
            } else {
                0
            };
            let up = previous[position];
            let upper_left = if position >= bytes_per_pixel {
                previous[position - bytes_per_pixel]
            } else {
                0
            };
            out.push(match tag {
                0 => byte,
                1 => byte.wrapping_sub(left),
                2 => byte.wrapping_sub(up),
                3 => byte.wrapping_sub(((u16::from(left) + u16::from(up)) / 2) as u8),
                _ => byte.wrapping_sub(paeth(left, up, upper_left)),
            });
        }
        previous = row.to_vec();
    }
    out
}

fn tiff_predicted(data: &[u8], columns: usize, colors: usize) -> Vec<u8> {
    data.chunks(columns)
        .flat_map(|row| {
            (0..row.len()).map(move |position| match position.checked_sub(colors) {
                Some(before) => row[position].wrapping_sub(row[before]),
                None => row[position],
            })
        })
        .collect()
}

fn predicted_pdf(data: &[u8], parameters: &str) -> Vec<u8> {
    filtered_pdf(
        &format!("/FlateDecode /DecodeParms << {parameters} >>"),
        &flate(data),
    )
}

#[test]
fn flate_predictors_read_like_an_unpredicted_stream() {
    let columns = 8;
    let program = predicted_program(columns);
    let mut cases: Vec<(String, Vec<u8>)> = Vec::new();
    for (predictor, tags) in [
        (10, vec![0u8]),
        (11, vec![1]),
        (12, vec![2]),
        (13, vec![3]),
        (14, vec![4]),
        (15, vec![0, 1, 2, 3, 4]),
    ] {
        cases.push((
            format!("/Predictor {predictor} /Columns {columns}"),
            png_predicted(&program, columns, 1, &tags),
        ));
    }
    cases.push((
        format!("/Predictor 2 /Columns {columns}"),
        tiff_predicted(&program, columns, 1),
    ));
    let rgb = predicted_program(12);
    cases.push((
        "/Predictor 2 /Columns 4 /Colors 3".to_owned(),
        tiff_predicted(&rgb, 12, 3),
    ));
    cases.push((
        "/Predictor 14 /Columns 4 /Colors 3".to_owned(),
        png_predicted(&rgb, 12, 3, &[4]),
    ));
    cases.push((
        "/Predictor 12 /Columns 3 /BitsPerComponent 4".to_owned(),
        png_predicted(&predicted_program(2), 2, 1, &[2]),
    ));
    cases.push(("/Predictor 1 /Columns 8".to_owned(), program.clone()));
    for (parameters, data) in cases {
        let text = document_text(
            &predicted_pdf(&data, &parameters),
            &ProcessingLimits::default(),
        )
        .unwrap_or_else(|error| panic!("{parameters}: {error:?}"));
        assert!(text.contains("Filter test"), "{parameters}: {text}");
    }
}

#[test]
fn predictor_parameters_apply_to_the_flate_filter_of_a_chain() {
    let columns = 8;
    let program = predicted_program(columns);
    let encoded = ascii_hex(&flate(&png_predicted(&program, columns, 1, &[2])));
    for decode_parms in [
        format!("[null << /Predictor 12 /Columns {columns} >>]"),
        format!("[<< >> << /Predictor 12 /Columns {columns} >>]"),
    ] {
        let data = filtered_pdf(
            &format!("[/ASCIIHexDecode /FlateDecode] /DecodeParms {decode_parms}"),
            &encoded,
        );
        let text = document_text(&data, &ProcessingLimits::default()).unwrap();
        assert!(text.contains("Filter test"), "{decode_parms}: {text}");
    }
}

#[test]
fn invalid_predictor_parameters_are_refused_naming_the_parameter() {
    let program = predicted_program(8);
    let png = png_predicted(&program, 8, 1, &[2]);
    let cases = [
        ("/Predictor 3 /Columns 8", "/Predictor", &png),
        ("/Predictor 16 /Columns 8", "/Predictor", &png),
        ("/Predictor 12 /Columns 0", "/Columns", &png),
        ("/Predictor 12 /Columns -1", "/Columns", &png),
        ("/Predictor 12 /Columns 8 /Colors 0", "/Colors", &png),
        (
            "/Predictor 12 /Columns 8 /BitsPerComponent 3",
            "/BitsPerComponent",
            &png,
        ),
        (
            "/Predictor 12 /Columns 8 /BitsPerComponent 0",
            "/BitsPerComponent",
            &png,
        ),
        (
            "/Predictor 2 /Columns 8 /BitsPerComponent 4",
            "/BitsPerComponent",
            &png,
        ),
        ("/Predictor 12 /Columns 9", "/Columns", &png),
        ("/Predictor 12 /Columns 1.5", "/Columns", &png),
    ];
    for (parameters, name, data) in cases {
        let error = document_text(
            &predicted_pdf(data, parameters),
            &ProcessingLimits::default(),
        )
        .unwrap_err();
        assert_eq!(error.code(), SafetyCode::UnsupportedContent, "{parameters}");
        assert!(
            error.detail().contains(name),
            "{parameters}: {}",
            error.detail()
        );
    }
    let mut bad_tag = png.clone();
    bad_tag[0] = 9;
    let error = document_text(
        &predicted_pdf(&bad_tag, "/Predictor 12 /Columns 8"),
        &ProcessingLimits::default(),
    )
    .unwrap_err();
    assert_eq!(error.code(), SafetyCode::UnsupportedContent);
    assert!(error.detail().contains("/Predictor"), "{}", error.detail());
}

#[test]
fn predictors_stay_inside_the_decoded_size_and_row_budgets() {
    let error = document_text(
        &predicted_pdf(
            &[0, 1, 2],
            "/Predictor 12 /Columns 9223372036854775807 /Colors 32",
        ),
        &ProcessingLimits::default(),
    )
    .unwrap_err();
    assert_eq!(error.code(), SafetyCode::LimitExceeded);
    let error = document_text(
        &predicted_pdf(&[2; 8], "/Predictor 12 /Columns 4294967296"),
        &ProcessingLimits::default(),
    )
    .unwrap_err();
    assert_eq!(error.code(), SafetyCode::LimitExceeded);
    let mut limits = ProcessingLimits::default();
    limits.pdf.max_stream_bytes = 1024;
    for parameters in ["/Predictor 12 /Columns 1", "/Predictor 2 /Columns 1"] {
        let error = document_text(
            &predicted_pdf(&vec![0u8; 4 * 1024 * 1024], parameters),
            &limits,
        )
        .unwrap_err();
        assert_eq!(error.code(), SafetyCode::LimitExceeded, "{parameters}");
    }
}

fn with_object(mut data: Vec<u8>, object: &str) -> Vec<u8> {
    let at = find_subslice(&data, b"xref\n").expect("xref");
    data.splice(at..at, object.bytes());
    data
}

fn indirect_parameters_pdf(decode_parms: &str, object: Option<&str>, data: &[u8]) -> Vec<u8> {
    let pdf = filtered_pdf(
        &format!("/FlateDecode /DecodeParms {decode_parms}"),
        &flate(data),
    );
    match object {
        Some(object) => with_object(pdf, &format!("9 0 obj\n{object}\nendobj\n")),
        None => pdf,
    }
}

#[test]
fn indirect_decode_parms_are_resolved_and_a_missing_target_means_no_predictor() {
    let program = predicted_program(8);
    let png = png_predicted(&program, 8, 1, &[2]);
    let predicted = "<< /Predictor 12 /Columns 8 >>";
    let cases: [(&str, Option<&str>, &[u8]); 8] = [
        ("9 0 R", Some(predicted), &png),
        ("9 0 R", Some("<< /Predictor 1 >>"), &program),
        ("9 0 R", None, &program),
        ("9 0 R", Some("42"), &program),
        ("[9 0 R]", Some(predicted), &png),
        ("[9 0 R]", None, &program),
        ("9 0 R", Some("[9 0 R]"), &program),
        ("9 0 R", Some("[null << /Predictor 1 >>"), &program),
    ];
    for (decode_parms, object, data) in cases {
        let pdf = indirect_parameters_pdf(decode_parms, object, data);
        let text = document_text(&pdf, &ProcessingLimits::default())
            .unwrap_or_else(|error| panic!("{decode_parms} {object:?}: {error:?}"));
        assert!(
            text.contains("Filter test"),
            "{decode_parms} {object:?}: {text}"
        );
    }
}

#[test]
fn a_resolved_indirect_dictionary_with_a_bad_predictor_is_refused() {
    let png = png_predicted(&predicted_program(8), 8, 1, &[2]);
    for (decode_parms, object) in [
        ("9 0 R", "<< /Predictor 3 /Columns 8 >>"),
        ("[9 0 R]", "<< /Predictor 12 /Columns 0 >>"),
    ] {
        let pdf = indirect_parameters_pdf(decode_parms, Some(object), &png);
        let error = document_text(&pdf, &ProcessingLimits::default()).unwrap_err();
        assert_eq!(error.code(), SafetyCode::UnsupportedContent, "{object}");
        assert!(error.detail().contains("/Predictor") || error.detail().contains("/Columns"));
    }
}

#[test]
fn a_flate_chunk_past_the_stream_limit_is_refused_before_it_is_appended() {
    let limit = 1024;
    let control = WorkControl::default();
    let mut limits = ProcessingLimits::default().pdf;
    limits.max_stream_bytes = limit;
    let mut budget = PdfBudget::new(limits, &control);
    let origin = StreamOrigin {
        object: 4,
        page: Some(1),
    };
    let mut out = Vec::new();
    let error = decode_stage(
        StreamFilter::Flate,
        origin,
        None,
        &flate(&[0; 1 << 20]),
        &mut out,
        &mut budget,
        &control,
    )
    .unwrap_err();
    assert_eq!(error.code(), SafetyCode::LimitExceeded);
    assert!(out.len() as u64 <= limit, "held {} bytes", out.len());
}
