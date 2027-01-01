#[path = "support/tiff_fixtures.rs"]
#[allow(dead_code)]
mod tiff_fixtures;

use iqleb_image::{
    decode_frame, set_charge_source, ChargeShortfall, ImageError, ImageMemoryDetail,
};

const LIMIT: u64 = 4;

fn refuse_above_limit(bytes: u64) -> Result<(), ChargeShortfall> {
    if bytes <= LIMIT {
        Ok(())
    } else {
        Err(ChargeShortfall {
            required: bytes,
            limit: 0,
        })
    }
}

#[test]
fn a_tiff_directory_larger_than_the_charge_limit_is_refused_with_the_core_sentence() {
    set_charge_source(refuse_above_limit);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("pages.tiff");
    std::fs::write(&path, tiff_fixtures::multipage_tiff()).unwrap();
    let Err(ImageError::NeedsMemory { detail, .. }) = decode_frame(&path, 0) else {
        panic!("expected a memory refusal");
    };
    assert!(
        matches!(detail, ImageMemoryDetail::Charged { .. }),
        "{detail:?}"
    );
    assert_eq!(
        detail.to_string(),
        "TIFF directory table requires 1 MiB; limit is 0 MiB"
    );
}
