use super::support::*;
use super::*;

fn plain_xref() -> Vec<u8> {
    xref_stream(XREF_STREAM, &xref_entries(&tree_compressed()), false, "")
}

fn flushed_stream(number: u32, dictionary: &str, data: &[u8]) -> Vec<u8> {
    stream_object_with(
        number,
        &format!("{dictionary} /Filter /FlateDecode"),
        &flate_sync_flushed(data),
    )
}

fn flushed_object_stream() -> Vec<u8> {
    let (first, data) = pack(&tree_members());
    flushed_stream(
        OBJECT_STREAM,
        &format!("/Type /ObjStm /N {} /First {first}", tree_members().len()),
        &data,
    )
}

fn rows(predicted: bool) -> Vec<u8> {
    xref_rows([1, 3, 3], &xref_entries(&tree_compressed()), predicted)
}

fn flushed_xref(predicted: bool) -> Vec<u8> {
    let size = xref_entries(&tree_compressed()).len();
    let parms = if predicted {
        " /DecodeParms << /Predictor 12 /Columns 7 >>"
    } else {
        ""
    };
    flushed_stream(
        XREF_STREAM,
        &format!("/Type /XRef /Size {size} /W [1 3 3] /Root 1 0 R{parms}"),
        &rows(predicted),
    )
}

fn text_of(data: &[u8]) -> String {
    document_text(data, &ProcessingLimits::default()).expect("converts")
}

fn reference() -> String {
    text_of(&compressed_pdf("Hello", true))
}

#[test]
fn a_sync_flushed_cross_reference_stream_is_read() {
    let object_streams = object_stream(OBJECT_STREAM, &tree_members(), true);
    for predicted in [false, true] {
        let data = assemble_with_xref("Hello", &object_streams, &flushed_xref(predicted));
        assert_eq!(text_of(&data), reference(), "predicted {predicted}");
    }
}

#[test]
fn a_sync_flushed_object_stream_is_read() {
    let data = assemble_with_xref("Hello", &flushed_object_stream(), &plain_xref());
    assert_eq!(text_of(&data), reference());
}

#[test]
fn a_file_with_every_stream_sync_flushed_is_read() {
    let data = assemble_with_xref("Hello", &flushed_object_stream(), &flushed_xref(true));
    assert_eq!(text_of(&data), reference());
}

#[test]
fn a_cross_reference_stream_cut_inside_a_block_is_still_refused() {
    let size = xref_entries(&tree_compressed()).len();
    let encoded = flate(&rows(false));
    let cut = stream_object_with(
        XREF_STREAM,
        &format!("/Type /XRef /Size {size} /W [1 3 3] /Root 1 0 R /Filter /FlateDecode"),
        &encoded[..encoded.len() - 7],
    );
    let data = assemble_with_xref(
        "Hello",
        &object_stream(OBJECT_STREAM, &tree_members(), true),
        &cut,
    );
    let error = parse_pdf(&data, &ProcessingLimits::default(), &WorkControl::default())
        .expect_err("refused");
    assert!(
        error.detail().contains("ends inside its deflate data"),
        "{}",
        error.detail()
    );
}

#[test]
fn a_sync_flushed_cross_reference_stream_ending_inside_a_predictor_row_is_refused() {
    let size = xref_entries(&tree_compressed()).len();
    let rows = rows(true);
    let cut = flushed_stream(
        XREF_STREAM,
        &format!(
            "/Type /XRef /Size {size} /W [1 3 3] /Root 1 0 R /DecodeParms << /Predictor 12 /Columns 7 >>"
        ),
        &rows[..rows.len() - 3],
    );
    let data = assemble_with_xref(
        "Hello",
        &object_stream(OBJECT_STREAM, &tree_members(), true),
        &cut,
    );
    let error = parse_pdf(&data, &ProcessingLimits::default(), &WorkControl::default())
        .expect_err("refused");
    assert!(
        error.detail().contains("ends inside a predictor row"),
        "{}",
        error.detail()
    );
}
