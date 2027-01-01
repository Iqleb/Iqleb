use super::support::*;
use iqleb_core::rich_content::{DocumentBlock, MAX_HTML_IMAGE_BYTES};
use iqleb_core::OutputFormat;
use serde_json::json;

fn picture(mime: &str, bytes: &[u8]) -> serde_json::Value {
    display(json!({mime: base64(bytes), "text/plain": "<Figure>"}))
}

#[test]
fn png_and_jpeg_outputs_become_images_with_the_text_form_as_alt_text() {
    let book = notebook(vec![code_cell(
        "plot()",
        vec![picture("image/png", PNG), picture("image/jpeg", JPEG)],
    )]);
    let document = read_value(&book);
    assert_eq!(images(&document), 2);
    let types: Vec<&str> = document
        .media
        .values()
        .map(|media| media.media_type.as_str())
        .collect();
    assert_eq!(types, ["image/png", "image/jpeg"]);
    let DocumentBlock::Image(image) = &blocks(&document)[1] else {
        panic!("an image follows the code block");
    };
    assert_eq!(image.alt_text.as_deref(), Some("<Figure>"));
}

#[test]
fn html_embeds_images_as_data_uris_and_markdown_and_text_do_not() {
    let book = notebook(vec![code_cell("plot()", vec![picture("image/png", PNG)])]);
    let html = convert_value(&book, OutputFormat::Html);
    assert!(
        html.contains(&format!("src=\"data:image/png;base64,{}\"", base64(PNG))),
        "{html}"
    );
    for target in [OutputFormat::Markdown, OutputFormat::PlainText] {
        let text = convert_value(&book, target);
        assert!(!text.contains("base64"), "{target:?}: {text}");
        assert!(!text.contains("data:"), "{target:?}: {text}");
    }
}

#[test]
fn data_that_is_not_a_png_or_jpeg_is_dropped_and_counted() {
    let book = notebook(vec![code_cell(
        "plot()",
        vec![
            picture("image/png", b"<svg onload=alert(1)></svg>"),
            picture("image/jpeg", PNG[..10].as_ref()),
            display(json!({"image/png": "not base64 !!", "text/plain": "kept text"})),
        ],
    )]);
    let document = read_value(&book);
    assert_eq!(images(&document), 0);
    let message = diagnostic_message(&document, "image").expect("diagnostic");
    assert!(message.starts_with("3 image"), "{message}");
    assert!(paragraph_texts(&document).contains(&"kept text".to_owned()));
}

#[test]
fn the_declared_type_does_not_decide_the_embedded_type() {
    let document = read_value(&notebook(vec![code_cell(
        "plot()",
        vec![picture("image/jpeg", PNG)],
    )]));
    let media = document.media.values().next().expect("one image");
    assert_eq!(media.media_type, "image/png");
}

#[test]
fn an_image_over_the_size_cap_is_dropped_and_counted() {
    let mut huge = PNG.to_vec();
    huge.resize(MAX_HTML_IMAGE_BYTES + 1, 0);
    let document = read_value(&notebook(vec![code_cell(
        "plot()",
        vec![picture("image/png", &huge), picture("image/png", PNG)],
    )]));
    assert_eq!(images(&document), 1);
    assert!(diagnostic_message(&document, "image").is_some());
}

#[test]
fn the_total_image_payload_is_capped() {
    let mut large = PNG.to_vec();
    large.resize(7 * 1024 * 1024, 0);
    let outputs = (0..6).map(|_| picture("image/png", &large)).collect();
    let document = read_value(&notebook(vec![code_cell("plot()", outputs)]));
    assert_eq!(images(&document), 4);
    let message = diagnostic_message(&document, "image").expect("diagnostic");
    assert!(message.starts_with("2 image"), "{message}");
}

#[test]
fn the_number_of_images_is_capped() {
    let outputs = (0..502).map(|_| picture("image/png", PNG)).collect();
    let document = read_value(&notebook(vec![code_cell("plot()", outputs)]));
    assert_eq!(images(&document), 500);
    let message = diagnostic_message(&document, "image").expect("diagnostic");
    assert!(message.starts_with("2 image"), "{message}");
}

#[test]
fn multi_line_base64_in_a_list_is_accepted() {
    let encoded = base64(PNG);
    let (head, tail) = encoded.split_at(8);
    let output = display(json!({"image/png": [format!("{head}\n"), tail]}));
    let document = read_value(&notebook(vec![code_cell("plot()", vec![output])]));
    assert_eq!(images(&document), 1);
}

#[test]
fn cell_attachments_follow_the_same_image_rule() {
    let cell = json!({
        "cell_type": "markdown",
        "metadata": {},
        "source": "![pasted](attachment:pasted.png)",
        "attachments": {
            "pasted.png": {"image/png": base64(PNG)},
            "notes.pdf": {"application/pdf": "JVBERi0="},
            "fake.png": {"image/png": "AAAA"}
        }
    });
    let document = read_value(&notebook(vec![cell]));
    assert_eq!(images(&document), 1);
    assert!(diagnostic_message(&document, "cell attachment").is_some());
    assert!(diagnostic_message(&document, "image").is_some());
    let html = convert_value(
        &notebook(vec![json!({
            "cell_type": "markdown", "metadata": {}, "source": "x",
            "attachments": {"pasted.png": {"image/png": base64(PNG)}}
        })]),
        OutputFormat::Html,
    );
    assert!(html.contains("alt=\"pasted.png\""), "{html}");
}

#[test]
fn attachments_of_a_raw_cell_are_read_as_those_of_a_markdown_cell() {
    let cell = json!({
        "cell_type": "raw", "metadata": {}, "source": "x",
        "attachments": {
            "pasted.png": {"image/png": base64(PNG)},
            "notes.txt": {"text/plain": "note"}
        }
    });
    let document = read_value(&notebook(vec![cell]));
    assert_eq!(images(&document), 1);
    assert!(diagnostic_message(&document, "cell attachment").is_some());
}
