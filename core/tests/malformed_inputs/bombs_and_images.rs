use super::support::*;

#[test]
fn declared_image_dimensions_are_rejected() {
    for name in [
        "png_declares_20000x20000",
        "png_declares_64000x64000",
        "png_declares_max_u32_square",
    ] {
        assert_eq!(
            outcome(&seed("image_header", name), "png", name),
            Some("needs-memory"),
            "{name} should be refused from its header, before any pixel buffer"
        );
    }
}

#[test]
fn a_compressed_text_bomb_is_rejected_mid_stream() {
    assert_eq!(
        outcome(&seed("zip_expansion", "zstd_rle_bomb"), "csv.zst", "zst"),
        Some("decompression-bomb"),
        "the decoded-byte ceiling must fire, and must survive the io::Error round trip"
    );
}

#[test]
fn an_oversized_zstd_window_is_refused() {
    let kind = outcome(
        &seed("zip_expansion", "zstd_window_1gib"),
        "csv.zst",
        "zstd_window_1gib",
    );
    assert_eq!(kind, Some("needs-memory"));
}
