use std::cell::Cell;

use iqleb_image::{
    decode_from_memory, set_charge_source, ChargeShortfall, ImageError, ImageMemoryDetail,
};

const RAW_SAMPLES: &[u8] = include_bytes!("support/raw_samples.jpg");

thread_local! {
    static LIMIT: Cell<u64> = const { Cell::new(u64::MAX) };
}

fn refuse_above_limit(bytes: u64) -> Result<(), ChargeShortfall> {
    let limit = LIMIT.get();
    if bytes <= limit {
        Ok(())
    } else {
        Err(ChargeShortfall {
            required: bytes,
            limit,
        })
    }
}

fn with_short_adobe(base: &[u8]) -> Vec<u8> {
    let segment = [0xFF, 0xEE, 0, 9, b'A', b'd', b'o', b'b', b'e', 0, 100];
    [&base[..2], &segment[..], &base[2..]].concat()
}

fn decoded_under(limit: u64, bytes: &[u8]) -> Result<(), ImageError> {
    set_charge_source(refuse_above_limit);
    LIMIT.set(limit);
    decode_from_memory(bytes).map(|_| ())
}

#[test]
fn a_jpeg_colour_repair_copy_above_the_charge_limit_is_refused() {
    let bytes = with_short_adobe(RAW_SAMPLES);
    let length = bytes.len() as u64;
    let Err(ImageError::NeedsMemory { detail, .. }) = decoded_under(length - 1, &bytes) else {
        panic!("expected a memory refusal");
    };
    assert_eq!(
        detail,
        ImageMemoryDetail::Charged {
            stage: "JPEG colour repair".to_string(),
            required: length,
            limit: length - 1,
        }
    );
    assert_eq!(
        detail.to_string(),
        "JPEG colour repair requires 1 MiB; limit is 0 MiB"
    );
}

#[test]
fn a_jpeg_colour_repair_copy_at_the_charge_limit_decodes() {
    let bytes = with_short_adobe(RAW_SAMPLES);
    decoded_under(bytes.len() as u64, &bytes).unwrap();
}

#[test]
fn a_jpeg_without_a_colour_repair_is_not_charged_for_a_copy() {
    decoded_under(0, RAW_SAMPLES).unwrap();
}
