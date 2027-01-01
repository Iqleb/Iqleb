mod support {
    pub mod zero_png;
}

use iqleb_image::{
    decode_frame, encode_to_memory, set_memory_budget_source, EncodeFormat, ImageError,
    ImageOptions,
};
use support::zero_png::zero_png;

const SIX_GIB: u64 = 6 * 1024 * 1024 * 1024;

#[test]
fn a_gif_encode_keeps_its_fixed_ceiling_whatever_the_budget() {
    set_memory_budget_source(|| SIX_GIB);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("canvas.png");
    std::fs::write(&path, zero_png(8192, 8448, 8, 2)).unwrap();
    let image = decode_frame(&path, 0).unwrap();
    let refusal = encode_to_memory(EncodeFormat::Gif, &image, ImageOptions::default());
    let Err(ImageError::EncodeNeedsMemory { .. }) = &refusal else {
        panic!("not refused: {:?}", refusal.map(|bytes| bytes.len()));
    };
    let text = refusal.unwrap_err().to_string();
    assert!(text.contains("512.0 MiB"), "{text}");
}
