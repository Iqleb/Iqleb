use super::*;

fn sample() -> Vec<u8> {
    let mut pdf = PdfWriter::new(Vec::new()).unwrap();
    let pages = pdf.reserve();
    let catalog = pdf.reserve();
    let content = pdf.reserve();
    pdf.stream(content, "", Filter::Flate, |out| out.write_all(b"q Q"))
        .unwrap();
    pdf.object(pages, "<< /Type /Pages /Kids [] /Count 0 >>")
        .unwrap();
    pdf.object(catalog, &format!("<< /Type /Catalog /Pages {pages} >>"))
        .unwrap();
    pdf.finish(catalog).unwrap()
}

fn find(haystack: &[u8], needle: &str) -> usize {
    haystack
        .windows(needle.len())
        .position(|window| window == needle.as_bytes())
        .unwrap()
}

fn line_after(bytes: &[u8], at: usize) -> &str {
    std::str::from_utf8(&bytes[at..])
        .unwrap()
        .lines()
        .next()
        .unwrap()
}

#[test]
fn every_cross_reference_entry_points_at_its_object() {
    let bytes = sample();
    let xref = find(
        &bytes, "
xref
",
    ) + 1;
    let start: usize = line_after(
        &bytes,
        find(
            &bytes,
            "startxref
",
        ) + 10,
    )
    .parse()
    .unwrap();
    assert_eq!(start, xref);
    let table = std::str::from_utf8(&bytes[xref..]).unwrap();
    let entries: Vec<&str> = table.lines().skip(2).take(5).collect();
    assert_eq!(entries[0], "0000000000 65535 f ");
    for (id, entry) in entries.iter().enumerate().skip(1) {
        assert_eq!(entry.len(), 19);
        let offset: usize = entry[..10].parse().unwrap();
        assert!(
            bytes[offset..].starts_with(
                format!(
                    "{id} 0 obj
"
                )
                .as_bytes()
            ),
            "{id}"
        );
    }
    assert!(table.contains(
        "trailer
<< /Size 5 /Root 2 0 R >>"
    ));
    assert!(table.ends_with(
        "%%EOF
"
    ));
    assert!(bytes.starts_with(
        b"%PDF-1.7
%"
    ));
}

#[test]
fn a_stream_length_object_counts_exactly_the_encoded_bytes() {
    let bytes = sample();
    let open = find(
        &bytes,
        ">>
stream
",
    ) + 10;
    let close = find(
        &bytes,
        "
endstream",
    );
    let declared: usize = line_after(
        &bytes,
        find(
            &bytes, "4 0 obj
",
        ) + 8,
    )
    .parse()
    .unwrap();
    assert_eq!(declared, close - open);
    let mut decoded = String::new();
    std::io::Read::read_to_string(
        &mut flate2::read::ZlibDecoder::new(&bytes[open..close]),
        &mut decoded,
    )
    .unwrap();
    assert_eq!(decoded, "q Q");
}

#[test]
fn an_unwritten_object_fails_the_finish() {
    let mut pdf = PdfWriter::new(Vec::new()).unwrap();
    let root = pdf.reserve();
    assert!(pdf.finish(root).is_err());
}

#[test]
fn writing_past_the_largest_addressable_pdf_is_refused() {
    let mut out = Counted {
        inner: io::sink(),
        written: MAX_PDF_BYTES - 2,
    };
    out.write_all(b"ab").unwrap();
    let error = out.write_all(b"c").unwrap_err();
    assert!(error.get_ref().unwrap().is::<OutputTooLarge>());
}

#[test]
fn a_failing_sink_is_told_apart_from_a_failing_source() {
    struct Broken;
    impl Write for Broken {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            Err(io::Error::other("disk full"))
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    let error = PdfWriter::new(Broken).err().unwrap();
    assert!(error.get_ref().unwrap().is::<SinkFailed>());
}

#[test]
fn reals_are_plain_decimals_without_exponents_or_negative_zero() {
    assert_eq!(real(595.275_590_551), "595.2756");
    assert_eq!(real(612.0), "612");
    assert_eq!(real(-0.00001), "0");
    assert_eq!(real(-12.5), "-12.5");
    assert_eq!(real(1e-9), "0");
    assert_eq!(real(14_400.0), "14400");
    assert_eq!(real(-0.0), "0");
    assert_eq!(real(-0.25), "-0.25");
    assert_eq!(real(0.0001), "0.0001");
}

fn rounded_exactly(value: f64) -> String {
    let text = format!("{value:.4}");
    match text.trim_end_matches('0').trim_end_matches('.') {
        "-0" => "0".to_string(),
        text => text.to_string(),
    }
}

#[test]
fn a_number_is_written_as_its_exact_value_rounded_to_four_places() {
    let halves = (0..60_000).map(|step| f64::from(step) / 20_000.0);
    let binary = (0..60_000).map(|step| f64::from(step) / 32_768.0);
    let single = (0..60_000).map(|step| f64::from(step as f32 * 0.123_457));
    let large = (0..2_000).map(|step| 1e8 - 0.05 + f64::from(step) / 20_000.0);
    let edges = [
        0.0,
        1e-9,
        0.000_05,
        0.99995,
        9_999.999_95,
        123_456_789.012_35,
        1e15,
        f64::MAX,
        f64::MIN_POSITIVE,
    ];
    for value in halves.chain(binary).chain(single).chain(large).chain(edges) {
        for near in [value, value.next_up(), value.next_down()] {
            assert_eq!(real(near), rounded_exactly(near), "{near:e}");
            assert_eq!(real(-near), rounded_exactly(-near), "-{near:e}");
        }
    }
}
