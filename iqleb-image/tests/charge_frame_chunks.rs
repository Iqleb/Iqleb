#[path = "support/animation_fixtures.rs"]
#[allow(dead_code)]
mod animation_fixtures;

use iqleb_image::{
    decode_frames, set_charge_source, ChargeShortfall, ImageError, ImageMemoryDetail,
};

fn refuse_above_twelve(bytes: u64) -> Result<(), ChargeShortfall> {
    if bytes <= 12 {
        Ok(())
    } else {
        Err(ChargeShortfall {
            required: bytes,
            limit: 0,
        })
    }
}

fn refused_stage(extension: &str, bytes: &[u8]) -> String {
    set_charge_source(refuse_above_twelve);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(format!("frames.{extension}"));
    std::fs::write(&path, bytes).unwrap();
    let Err(ImageError::NeedsMemory { detail, .. }) = decode_frames(&path, |_| true) else {
        panic!("expected a memory refusal");
    };
    let ImageMemoryDetail::Charged { stage, .. } = detail else {
        panic!("expected a charged refusal: {detail:?}");
    };
    stage
}

#[test]
fn a_wide_animated_png_chunk_above_the_charge_limit_is_refused() {
    let bytes =
        animation_fixtures::apng_wide(3, 2, 6, &[([0, 0, 3, 2], 0, 0, [1000, 2000, 3000, 65535])]);
    assert_eq!(refused_stage("png", &bytes), "APNG chunk");
}

#[test]
fn an_animated_webp_frame_above_the_charge_limit_is_refused() {
    let bytes = animation_fixtures::animated_webp();
    assert_eq!(refused_stage("webp", &bytes), "animated WebP frame");
}
