use super::super::test_support::content_pdf;
use super::super::*;
use super::support::*;

fn omitted_inline_images(report: &PdfImportReport) -> usize {
    report
        .document
        .diagnostics
        .iter()
        .filter(|diagnostic| {
            diagnostic.construct == "inline image"
                && diagnostic.location.page == Some(1)
                && diagnostic.action == DiagnosticAction::Omitted
                && diagnostic.message.contains("inline image")
                && diagnostic.message.contains("not a JPEG image")
                && diagnostic.message.contains("was omitted")
        })
        .count()
}

#[test]
fn every_non_jpeg_inline_image_is_omitted_with_a_warning_and_keeps_the_text() {
    let flate = [
        0x78, 0x9c, 0x63, 0x60, 0x60, 0x60, 0x00, 0x00, 0x00, 0x0d, 0x00, 0x04,
    ];
    let variants: Vec<Vec<u8>> = vec![
        b"BI /W 4 /H 1 /CS /G /BPC 8 ID ABCD\nEI".to_vec(),
        b"BI /W 2 /H 2 /CS /G /BPC 8 ID\n\x00\x80\xff\x40\nEI".to_vec(),
        b"BI /W 2 /H 2 /CS /G /BPC 8 /F /AHx ID\n00 80 ff 40>\nEI".to_vec(),
        b"BI /W 2 /H 2 /BPC 8 /CS /RGB ID 0123456789ab EI".to_vec(),
        b"BI /W 8 /H 2 /IM true ID \xaa\x55\nEI".to_vec(),
        b"BI /W 4 /H 1 /BPC 8 /CS /G /L 4 ID ABCD EI".to_vec(),
        b"BI /W 4 /H 1 /BPC 8 /CS /G /DP << /K -1 >> /D [1 0] ID ABCD EI".to_vec(),
        b"BI /W 4 /H 1 /BPC 8 /CS [/I /RGB 1 <00ff00ff0000>] ID ABCD EI".to_vec(),
        [
            &b"BI /W 2 /H 2 /BPC 8 /CS /RGB /F /Fl ID\n"[..],
            &flate,
            b"\nEI",
        ]
        .concat(),
    ];
    for image in variants {
        let report = inline_report(&inline_page(&image));
        assert!(format!("{:?}", report.document).contains("Text after the image"));
        assert_eq!(omitted_inline_images(&report), 1, "{image:?}");
    }
}

#[test]
fn inline_image_data_that_looks_like_operators_never_adds_text() {
    for image in [
        &b"BI /W 12 /H 1 /BPC 8 /CS /G ID (INJECT) Tj\nEI"[..],
        b"BI /W 24 /H 1 /BPC 8 /CS /G ID BT (INJECT) Tj ET\nEI",
        b"BI /W 24 /H 1 /BPC 8 /CS /G ID Q Q Q EI EI EI EI EI EI\nEI",
        b"BI /W 8 /H 1 /BPC 8 /CS /G /F /AHx ID (INJECT) Tj >\nEI",
    ] {
        let report = inline_report(&inline_page(image));
        let text = format!("{:?}", report.document);
        assert!(!text.contains("INJECT"), "{image:?}");
        assert!(text.contains("Text after the image"), "{image:?}");
        assert_eq!(omitted_inline_images(&report), 1, "{image:?}");
    }
}

#[test]
fn inline_images_between_text_operators_keep_both_runs() {
    let data = content_pdf(
        b"BT /F1 12 Tf 72 400 Td (First) Tj\nq 10 0 0 10 72 400 cm BI /W 2 /H 2 /BPC 8 /CS /G ID\n\x01\x02\x03\x04\nEI Q\n(Second) Tj ET",
    );
    let report = inline_report(&data);
    let text = format!("{:?}", report.document);
    assert!(text.contains("First") && text.contains("Second"));
    assert_eq!(omitted_inline_images(&report), 1);
}

#[test]
fn a_page_with_only_omitted_inline_images_refuses_naming_images() {
    let data = content_pdf(
        b"q 100 0 0 100 72 500 cm\nBI /W 2 /H 2 /BPC 8 /CS /G ID\n\x01\x02\x03\x04\nEI\nQ\n",
    );
    let error = parse_pdf(&data, &ProcessingLimits::default(), &WorkControl::default())
        .expect_err("nothing on the page can be kept");
    assert_eq!(error.code(), SafetyCode::UnsupportedContent);
    assert!(error.detail().contains("only images"), "{}", error.detail());
}

#[test]
fn malformed_or_unterminated_inline_images_warn_and_keep_the_rest_of_the_page() {
    for content in [
        &b"BT /F1 12 Tf 72 400 Td (kept) Tj ET BI /IM ID ABCD EI"[..],
        b"BT /F1 12 Tf 72 400 Td (kept) Tj ET BI /W /H /BPC ID ABCD EI",
        b"BT /F1 12 Tf 72 400 Td (kept) Tj ET BI W 2 ID ABCD EI",
        b"BT /F1 12 Tf 72 400 Td (kept) Tj ET BI /W 2 /H 2 /BPC/H 2 ID ABCD EI",
        b"BT /F1 12 Tf 72 400 Td (kept) Tj ET BI /W 2 /H",
        b"BT /F1 12 Tf 72 400 Td (kept) Tj ET BI /W 2 /H 2 /BPC 8 /CS /G ID ABCD",
        b"BT /F1 12 Tf 72 400 Td (kept) Tj ET BI /W 2 /H 2 /BPC 8 /CS /G ID",
    ] {
        let report = inline_report(&content_pdf(content));
        assert!(
            format!("{:?}", report.document).contains("kept"),
            "{content:?}"
        );
        let messages = inline_messages(&report);
        assert_eq!(messages.len(), 1, "{content:?}");
        assert!(messages[0].contains("could not be read"), "{content:?}");
    }
    let mut content = b"BT /F1 12 Tf 72 400 Td (kept) Tj ET\n".to_vec();
    content.extend_from_slice(&b"BI ".repeat(2000));
    let report = inline_report(&content_pdf(&content));
    let messages = inline_messages(&report);
    assert_eq!(messages.len(), 1);
    assert!(messages[0].contains("2000") && messages[0].contains("could not be read"));
}

#[test]
fn repeated_unterminated_inline_images_scan_in_linear_time() {
    for count in [10_000usize, 100_000, 1_000_000] {
        let data = content_pdf(&b"BI ".repeat(count));
        let control = WorkControl::with_timeout(
            crate::document_security::CancellationToken::new(),
            std::time::Duration::from_secs(5),
        );
        let error = parse_pdf(&data, &ProcessingLimits::default(), &control).unwrap_err();
        assert_ne!(error.code(), SafetyCode::TimedOut, "{count}");
    }
}

#[test]
fn many_terminated_inline_images_scan_in_linear_time() {
    for count in [2_000usize, 20_000, 100_000] {
        let mut content = b"BT /F1 12 Tf 72 700 Td (kept) Tj ET\n".to_vec();
        content.extend_from_slice(&b"BI /W 1 /H 1 /BPC 8 /CS /G ID\n\x01\nEI\n".repeat(count));
        let control = WorkControl::with_timeout(
            crate::document_security::CancellationToken::new(),
            std::time::Duration::from_secs(10),
        );
        let report = parse_pdf(
            &content_pdf(&content),
            &ProcessingLimits::default(),
            &control,
        )
        .expect("terminated inline images are skipped");
        assert!(format!("{:?}", report.document).contains("kept"), "{count}");
        let messages = inline_messages(&report);
        assert_eq!(messages.len(), 1, "{count}");
        let expected = format!("{count} PDF inline images");
        assert!(messages[0].starts_with(&expected), "{count}");
    }
}

#[test]
fn the_true_ei_is_found_when_non_ascii_text_follows_it() {
    let data: Vec<u8> = (0x80u8..0x8c).collect();
    for filter in [&b""[..], b" /F /Fl"] {
        let mut image = b"BI /W 2 /H 2 /BPC 8 /CS /Cs1".to_vec();
        image.extend_from_slice(filter);
        image.extend_from_slice(b" ID ");
        image.extend_from_slice(&data);
        image.extend_from_slice(b" EI");
        let mut content = b"BT /F1 12 Tf 72 700 Td (BEFORE) Tj ET q ".to_vec();
        content.extend_from_slice(&image);
        content.extend_from_slice(b" (\xe9) Tj Q BT /F1 12 Tf 72 600 Td (MIDDLE) Tj ET q ");
        content.extend_from_slice(&image);
        content.extend_from_slice(b" Q BT /F1 12 Tf 72 500 Td (AFTER) Tj ET");
        let report = inline_report(&content_pdf(&content));
        let text = format!("{:?}", report.document);
        for word in ["BEFORE", "MIDDLE", "AFTER"] {
            assert!(text.contains(word), "{filter:?} {word}");
        }
        assert_eq!(inline_messages(&report).len(), 1);
        assert!(inline_messages(&report)[0].starts_with("2 PDF inline images"));
    }
}

#[test]
fn a_jpeg_inline_image_with_a_false_ei_inside_keeps_the_following_text() {
    let mut jpeg = vec![0xff, 0xd8, 0xff, 0xe0, 0x80, 0x81];
    jpeg.extend_from_slice(&[0x90; 1300]);
    jpeg.extend_from_slice(&[0xff, 0xd9]);
    let mut content =
        b"BT /F1 12 Tf 72 700 Td (BEFORE) Tj ET q 10 0 0 10 0 0 cm BI /W 8 /H 8 /BPC 8 /CS /RGB /F /DCT ID\n".to_vec();
    content.extend_from_slice(&jpeg);
    content.extend_from_slice(b"\nEI (\xe9) Tj Q BT /F1 12 Tf 72 600 Td (MIDDLE) Tj ET");
    let report = inline_report(&content_pdf(&content));
    let text = format!("{:?}", report.document);
    assert!(text.contains("BEFORE") && text.contains("MIDDLE"));
    assert_eq!(report.document.media.len(), 1);
}

#[test]
fn thousands_of_omitted_inline_images_are_one_warning() {
    for image in [
        &b"q 1 0 0 1 0 0 cm BI /W 1 /H 1 /BPC 8 /CS /G ID \x01 EI Q\n"[..],
        b"q 1 0 0 1 0 0 cm BI /W 8 /H 1 /IM true ID \xaa EI Q\n",
    ] {
        let mut content = b"BT /F1 12 Tf 72 400 Td (kept) Tj ET\n".to_vec();
        content.extend_from_slice(&image.repeat(1100));
        let report = inline_report(&content_pdf(&content));
        assert!(format!("{:?}", report.document).contains("kept"));
        let messages = inline_messages(&report);
        assert_eq!(messages.len(), 1);
        assert!(messages[0].starts_with("1100 PDF inline images"));
    }
}

#[test]
fn ascii85_and_asciihex_data_end_at_their_terminator_even_with_ei_inside() {
    for image in [
        &b"BI /W 4 /H 4 /BPC 8 /CS /RGB /F /A85 ID\n87cURD]i,\"Ebo80\nEI/BO7g~>\nEI"[..],
        b"BI /W 4 /H 4 /BPC 8 /CS /RGB /F [/A85 /Fl] ID\n87cURD]i,\"Ebo80\nEI/BO7g~>\nEI",
        b"BI /W 2 /H 2 /BPC 8 /CS /G /F /AHx ID\n00 80 ff 40>\nEI",
    ] {
        let report = inline_report(&inline_page(image));
        assert!(format!("{:?}", report.document).contains("Text after the image"));
        assert_eq!(omitted_inline_images(&report), 1, "{image:?}");
    }
}

#[test]
fn repeated_unreadable_inline_images_scan_in_linear_time() {
    for count in [2_000usize, 5_000, 20_000] {
        let mut content = b"BT /F1 12 Tf 72 400 Td (kept) Tj ET\n".to_vec();
        content.extend_from_slice(&b"BI /W 1 /H 1 /BPC 8 ID ".repeat(count));
        let control = WorkControl::with_timeout(
            crate::document_security::CancellationToken::new(),
            std::time::Duration::from_secs(10),
        );
        let report = parse_pdf(
            &content_pdf(&content),
            &ProcessingLimits::default(),
            &control,
        )
        .expect("unreadable inline images are skipped");
        let messages = inline_messages(&report);
        assert_eq!(messages.len(), 1, "{count}");
        assert!(
            messages[0].starts_with(&format!("{count} PDF inline images")),
            "{count}"
        );
    }
}

#[test]
fn a_following_inline_image_with_binary_data_does_not_hide_the_true_ei() {
    let image = b"BI /W 2 /H 2 /BPC 8 /CS /Cs1 ID \x80\x81\x82\x83 EI\nQ\nq 50 0 0 50 72 300 cm\nBI /W 2 /H 2 /BPC 8 /CS /Cs1 ID\n\x01\x02\x03\x04\nEI\nQ\n";
    let mut content = b"BT /F1 12 Tf 72 700 Td (BEFORE) Tj ET q ".to_vec();
    content.extend_from_slice(image);
    content.extend_from_slice(b"BT /F1 12 Tf 72 600 Td (AFTER) Tj ET");
    let report = inline_report(&content_pdf(&content));
    let text = format!("{:?}", report.document);
    assert!(text.contains("BEFORE") && text.contains("AFTER"));
    assert!(inline_messages(&report)[0].starts_with("2 PDF inline images"));
}

#[test]
fn ascii_filtered_inline_images_without_a_terminator_scan_in_linear_time() {
    for (filter, tail) in [("/A85", ""), ("/AHx", ""), ("/A85", "~>"), ("/AHx", ">")] {
        let mut content = b"BT /F1 12 Tf 72 700 Td (kept) Tj ET\n".to_vec();
        content.extend_from_slice(
            &format!("BI /W 1 /H 1 /F {filter} ID abc EI\n")
                .into_bytes()
                .repeat(25_000),
        );
        content.extend_from_slice(format!("BI /W 1 /H 1 /F {filter} ID abc{tail} EI\n").as_bytes());
        let control = WorkControl::with_timeout(
            crate::document_security::CancellationToken::new(),
            std::time::Duration::from_secs(10),
        );
        let report = parse_pdf(
            &content_pdf(&content),
            &ProcessingLimits::default(),
            &control,
        )
        .expect("images without a terminator are skipped");
        assert!(
            format!("{:?}", report.document).contains("kept"),
            "{filter}"
        );
        let messages = inline_messages(&report);
        assert_eq!(messages.len(), 1, "{filter}");
        assert!(
            messages[0].starts_with("25001 PDF inline images"),
            "{filter} {tail} {}",
            messages[0]
        );
    }
}
