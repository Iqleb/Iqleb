use super::*;

const GIB: u64 = 1024 * MIB;

#[test]
fn the_limit_is_a_third_of_the_budget_up_to_the_cap() {
    assert_eq!(budgeted_alloc_bytes(0), 0);
    assert_eq!(budgeted_alloc_bytes(2), 0);
    assert_eq!(budgeted_alloc_bytes(3), 1);
    assert_eq!(budgeted_alloc_bytes(64 * MIB), 64 * MIB / 3);
    assert_eq!(budgeted_alloc_bytes(3 * 512 * MIB), 512 * MIB);
    assert_eq!(budgeted_alloc_bytes(2 * GIB), 2 * GIB / 3);
    assert_eq!(budgeted_alloc_bytes(3 * GIB - 1), GIB - 1);
    assert_eq!(budgeted_alloc_bytes(3 * GIB), GIB);
    assert_eq!(budgeted_alloc_bytes(3 * GIB + 3), GIB);
    assert_eq!(budgeted_alloc_bytes(u64::MAX), GIB);
}

#[test]
fn every_still_follows_the_budget_but_a_decode_without_a_format() {
    for format in [
        ImageFormat::Png,
        ImageFormat::Jpeg,
        ImageFormat::WebP,
        ImageFormat::Tiff,
        ImageFormat::Gif,
        ImageFormat::Bmp,
    ] {
        assert!(Decoding::Still(Some(format)).follows_budget(), "{format:?}");
    }
    assert!(!Decoding::Still(None).follows_budget());
    assert_eq!(
        decode_alloc_bytes(Decoding::Still(None)),
        MAX_DECODE_ALLOC_BYTES
    );
}

#[test]
fn a_png_jpeg_bmp_or_webp_is_charged_its_measured_multiple_over_the_accounting_one() {
    use image::ColorType::{La16, Rgb16, Rgb8, Rgba16, Rgba8, L8};
    let charged =
        |format, color, decoded| charged_bytes(Decoding::Still(Some(format)), color, decoded);
    assert_eq!(charged(ImageFormat::Jpeg, Rgb8, 6000), 7800);
    assert_eq!(charged(ImageFormat::Jpeg, L8, 6001), 7802);
    assert_eq!(charged(ImageFormat::WebP, Rgba8, 4000), 5200);
    assert_eq!(charged(ImageFormat::WebP, Rgb8, 4001), 5202);
    assert_eq!(charged(ImageFormat::Bmp, Rgb8, 5000), 6000);
    assert_eq!(charged(ImageFormat::Bmp, Rgb8, 5001), 6002);
    for color in [L8, Rgb8, Rgba8] {
        assert_eq!(
            charged(ImageFormat::Png, color, 12_000),
            16_000,
            "{color:?}"
        );
    }
    for color in [La16, Rgb16, Rgba16] {
        assert_eq!(
            charged(ImageFormat::Png, color, 12_000),
            18_400,
            "{color:?}"
        );
    }
    assert_eq!(charged(ImageFormat::Png, L8, 12_001), 16_002);
    assert_eq!(
        charged(ImageFormat::Png, image::ColorType::L16, 12_001),
        18_402
    );
    assert_eq!(
        charged(ImageFormat::Png, Rgb8, u64::MAX),
        u64::MAX.div_ceil(3000)
    );
}

#[test]
fn the_other_decoders_are_charged_their_decoded_size() {
    for format in [ImageFormat::Tiff, ImageFormat::Gif] {
        let decoding = Decoding::Still(Some(format));
        assert_eq!(
            charged_bytes(decoding, image::ColorType::Rgba16, 12_345),
            12_345
        );
    }
    for format in [ImageFormat::Png, ImageFormat::Jpeg, ImageFormat::WebP] {
        let decoding = Decoding::Frames(format);
        assert_eq!(
            charged_bytes(decoding, image::ColorType::Rgba16, 12_345),
            12_345
        );
    }
    let unknown = Decoding::Still(None);
    assert_eq!(
        charged_bytes(unknown, image::ColorType::Rgba16, 12_345),
        12_345
    );
}

#[test]
fn gif_png_and_webp_frames_follow_the_budget() {
    for format in [ImageFormat::Gif, ImageFormat::Png, ImageFormat::WebP] {
        assert!(Decoding::Frames(format).follows_budget(), "{format:?}");
    }
}

#[test]
fn a_frame_fan_out_is_bounded_by_the_budget_over_the_widest_frame() {
    let per_frame = 4000 * 3000 * 8 * DECODE_PEAK_MULTIPLE;
    assert_eq!(frames_within(per_frame * 5, 4000, 3000), 5);
    assert_eq!(frames_within(per_frame * 5 - 1, 4000, 3000), 4);
    assert_eq!(frames_within(per_frame - 1, 4000, 3000), 1);
    assert_eq!(frames_within(0, 4000, 3000), 1);
    assert_eq!(frames_within(1, 0, 0), 1);
    assert_eq!(frames_within(u64::MAX, 0, 0), usize::MAX);
}

#[test]
fn the_advice_names_the_variable_only_where_it_raises_the_limit() {
    let gif = Decoding::Frames(ImageFormat::Gif);
    let advice = |format, needed, strips| budget_advice(format, needed, strips, 0, None, 0);
    assert_eq!(
        advice(gif, 549 * MIB, false),
        format!(
            "; IQLEB_MEMORY_BUDGET_MB={} or more would allow it",
            549 * 3
        )
    );
    assert_eq!(
        advice(gif, GIB, false),
        "; IQLEB_MEMORY_BUDGET_MB=3072 or more would allow it"
    );
    assert_eq!(
        advice(gif, GIB + 1, false),
        "; no setting raises it above 1.0 GiB, so only a smaller image fits"
    );
    assert_eq!(
        advice(Decoding::Still(None), 600 * MIB, true),
        "; no setting raises this limit, so only a smaller image fits"
    );
    assert_eq!(
        advice(gif, GIB, true),
        "; IQLEB_MEMORY_BUDGET_MB=3072 or more would allow it, or re-saving it in strips of a few rows would fit"
    );
    assert_eq!(
        advice(gif, GIB + 1, true),
        "; no setting raises it above 1.0 GiB, but re-saving it in strips of a few rows would fit"
    );
}

#[test]
fn the_advice_names_the_address_space_limit_where_it_is_what_binds() {
    let gif = Decoding::Frames(ImageFormat::Gif);
    let needed = 100 * MIB;
    let kilobytes = (3 * needed + ADDRESS_SPACE_OVERHEAD_BYTES) / 1024;
    assert_eq!(kilobytes, 569_344);
    assert_eq!(
        budget_advice(gif, needed, false, needed, Some(needed - 1), 0),
        "; raising the address-space limit (ulimit -v) to 569344 KiB or more would allow it"
    );
    assert_eq!(
        budget_advice(gif, needed, false, needed - 1, Some(needed - 1), 0),
        "; IQLEB_MEMORY_BUDGET_MB=300 together with an address-space limit (ulimit -v) of 569344 KiB or more would allow it"
    );
    assert_eq!(
        budget_advice(gif, needed, false, needed - 1, Some(needed), 0),
        "; IQLEB_MEMORY_BUDGET_MB=300 or more would allow it"
    );
    assert_eq!(
        budget_advice(gif, needed, false, needed - 1, None, 0),
        "; IQLEB_MEMORY_BUDGET_MB=300 or more would allow it"
    );
    assert_eq!(
        budget_advice(gif, needed, true, needed, Some(needed - 1), 0),
        "; raising the address-space limit (ulimit -v) to 569344 KiB or more would allow it, or re-saving it in strips of a few rows would fit"
    );
    assert_eq!(
        budget_advice(gif, needed + 1, false, needed + 1, Some(needed - 1), 0),
        "; raising the address-space limit (ulimit -v) to 569345 KiB or more would allow it"
    );
}

#[test]
fn an_address_space_limit_leaves_a_third_of_what_is_left_after_a_fixed_overhead() {
    let overhead = ADDRESS_SPACE_OVERHEAD_BYTES;
    assert_eq!(address_space_alloc_bytes(0), 0);
    assert_eq!(address_space_alloc_bytes(overhead - 1), 0);
    assert_eq!(address_space_alloc_bytes(overhead + 2), 0);
    assert_eq!(address_space_alloc_bytes(overhead + 3), 1);
    assert_eq!(address_space_alloc_bytes(overhead + 3 * GIB - 1), GIB - 1);
    assert_eq!(address_space_alloc_bytes(overhead + 3 * GIB), GIB);
    assert_eq!(address_space_alloc_bytes(overhead + 3 * GIB + 3), GIB);
    assert_eq!(address_space_alloc_bytes(u64::MAX), GIB);
    assert_eq!(address_space_alloc_bytes(2_048_000_000), 593_188_181);
}

#[test]
fn the_sized_detail_states_the_need_and_the_limit() {
    let ImageMemoryDetail::DecoderLimits {
        max_alloc, message, ..
    } = sized_limits_detail(
        Decoding::Frames(ImageFormat::Gif),
        576_000_000,
        "decoding it",
        None,
        None,
    )
    else {
        panic!("not a decoder limit");
    };
    assert_eq!(max_alloc, "512.0 MiB");
    assert_eq!(
        message,
        "decoding it needs 549.3 MiB of working memory, above the 512.0 MiB limit; \
         IQLEB_MEMORY_BUDGET_MB=1648 or more would allow it"
    );
}

#[test]
fn a_figure_is_divided_by_a_mebibyte_not_by_a_mebibyte_and_a_byte() {
    assert_eq!(mebibytes(0), "0.0 MiB");
    assert_eq!(mebibytes(100 * MIB + 3 * MIB / 4), "100.8 MiB");
    assert_eq!(mebibytes(100 * MIB + MIB / 4), "100.2 MiB");
}

#[test]
fn strips_are_advised_only_when_the_decoded_size_alone_fits() {
    let tiff = Decoding::Still(Some(ImageFormat::Tiff));
    let message = |without_strips| {
        let ImageMemoryDetail::DecoderLimits { message, .. } =
            sized_limits_detail(tiff, 600 * MIB, "decoding this page", without_strips, None)
        else {
            panic!("not a decoder limit");
        };
        message
    };
    assert!(message(Some(512 * MIB)).ends_with("or re-saving it in strips of a few rows would fit"));
    assert!(message(Some(512 * MIB + 1))
        .ends_with("IQLEB_MEMORY_BUDGET_MB=1800 or more would allow it"));
    assert!(message(None).ends_with("IQLEB_MEMORY_BUDGET_MB=1800 or more would allow it"));
}

#[test]
fn an_empty_animation_canvas_does_not_divide_by_zero() {
    let limit = decode_alloc_bytes(Decoding::Frames(ImageFormat::Png));
    assert_eq!(
        apng_concurrency(0, 0, image::ColorType::Rgba8),
        usize::try_from(limit).unwrap_or(usize::MAX)
    );
    let limit = decode_alloc_bytes(Decoding::Frames(ImageFormat::WebP));
    assert_eq!(
        animated_webp_concurrency((0, 0, false)),
        usize::try_from(limit).unwrap_or(usize::MAX)
    );
}

#[test]
fn the_advice_for_a_charge_past_the_u64_range_saturates() {
    assert_eq!(
        raise_advice(1 << 63, 3, 0, None, (1, 1), 0),
        "; IQLEB_MEMORY_BUDGET_MB=17592186044416 or more would allow it"
    );
    assert_eq!(
        raise_advice(1 << 63, 3, u64::MAX, Some(0), (1, 1), 0),
        "; raising the address-space limit (ulimit -v) to 18014398509481984 KiB or more would allow it"
    );
}

#[test]
fn an_apng_charge_saturates_instead_of_wrapping() {
    use image::ColorType::{Rgb16, Rgba16, Rgba8};
    for color in [Rgba8, Rgb16, Rgba16] {
        assert_eq!(apng_decode_bytes(u32::MAX, u32::MAX, color), u64::MAX);
        assert_eq!(apng_decode_bytes(0, u32::MAX, color), 0);
    }
    assert_eq!(apng_decode_bytes(100, 100, Rgba8), 200_000);
    assert_eq!(apng_decode_bytes(100, 100, Rgb16), 180_000);
    assert_eq!(apng_decode_bytes(100, 100, Rgba16), 160_000);
}

#[test]
fn a_canvas_past_the_pixel_range_is_refused_with_both_settings_named() {
    let message = webp_encode_verdict(
        image::ColorType::L8,
        1 << 31,
        1 << 31,
        1,
        1 << 40,
        Some(1 << 40),
    )
    .unwrap_err()
    .to_string();
    assert!(
        message.ends_with(
            "; IQLEB_MEMORY_BUDGET_MB=17592186044416 together with an address-space limit \
             (ulimit -v) of 18014398509481984 KiB or more would allow it"
        ),
        "{message}"
    );
}

#[test]
fn the_output_allowance_of_a_canvas_past_the_pixel_range_saturates() {
    assert_eq!(
        webp_output_allowance_bytes(image::ColorType::L8, u32::MAX, u32::MAX),
        u64::MAX
    );
}

#[test]
fn the_advice_scales_with_the_number_of_files_converting_at_once() {
    let needed = 100 * MIB;
    assert_eq!(
        raise_advice(needed, 3, 0, None, (4, 4), 0),
        "; IQLEB_MEMORY_BUDGET_MB=1200 or more would allow it"
    );
    assert_eq!(
        raise_advice(needed, 3, 0, Some(0), (4, 4), 0),
        format!(
            "; IQLEB_MEMORY_BUDGET_MB=1200 together with an address-space limit (ulimit -v) of {} KiB or more would allow it",
            4 * (300 * 1024 + 256 * 1024)
        )
    );
}

#[test]
fn the_budget_is_scaled_by_the_files_of_the_advised_budget_not_of_the_refused_run() {
    let needed = 100 * MIB;
    assert_eq!(
        raise_advice(needed, 3, 0, None, (1, 4), 0),
        "; IQLEB_MEMORY_BUDGET_MB=1200 or more would allow it"
    );
    assert_eq!(
        raise_advice(needed, 3, 0, Some(0), (1, 4), 0),
        format!(
            "; IQLEB_MEMORY_BUDGET_MB=1200 together with an address-space limit (ulimit -v) of {} KiB or more would allow it",
            4 * (300 * 1024 + 256 * 1024)
        )
    );
    assert_eq!(
        raise_advice(needed, 3, u64::MAX, Some(0), (2, 4), 0),
        format!(
            "; raising the address-space limit (ulimit -v) to {} KiB or more would allow it",
            2 * (300 * 1024 + 256 * 1024)
        )
    );
}

#[test]
fn the_advised_budget_is_never_below_the_floor_of_another_stage() {
    let needed = 100 * MIB;
    assert_eq!(
        raise_advice(needed, 3, 0, None, (1, 2), 916),
        "; IQLEB_MEMORY_BUDGET_MB=916 or more would allow it"
    );
    assert_eq!(
        raise_advice(needed, 3, 0, None, (1, 4), 916),
        "; IQLEB_MEMORY_BUDGET_MB=1200 or more would allow it"
    );
}

#[test]
fn a_refused_encode_advises_at_least_the_share_its_decode_was_charged() {
    let advice = |decoding, charge| {
        note_decode_charge(decoding, charge);
        webp_encode_verdict(image::ColorType::L8, 1024, 1024, 1, MIB, None)
            .unwrap_err()
            .to_string()
    };
    let bmp = Decoding::Still(Some(ImageFormat::Bmp));
    assert!(advice(bmp, 310 * MIB).ends_with("; IQLEB_MEMORY_BUDGET_MB=930 or more would allow it"));
    assert!(advice(bmp, MIB / 3).ends_with("; IQLEB_MEMORY_BUDGET_MB=9 or more would allow it"));
    assert!(advice(Decoding::Still(None), 310 * MIB)
        .ends_with("; IQLEB_MEMORY_BUDGET_MB=9 or more would allow it"));
}

#[test]
fn a_new_decode_forgets_the_share_of_the_previous_file() {
    note_decode_charge(Decoding::Still(Some(ImageFormat::Bmp)), 310 * MIB);
    forget_decode_charge();
    let refusal = webp_encode_verdict(image::ColorType::L8, 1024, 1024, 1, MIB, None)
        .unwrap_err()
        .to_string();
    assert!(refusal.ends_with("; IQLEB_MEMORY_BUDGET_MB=9 or more would allow it"));
}

#[test]
fn a_decode_iqleb_does_itself_records_the_share_it_was_charged() {
    forget_decode_charge();
    let bmp = Decoding::Still(Some(ImageFormat::Bmp));
    check_in_house_decode("flat.bmp", "BMP", bmp, 10, 10, 4).unwrap();
    assert_eq!(DECODE_SHARE.get(), 1200);
}

#[test]
fn a_frame_decode_replaces_the_share_of_the_previous_file() {
    let dir = tempfile::tempdir().unwrap();
    let gif = dir.path().join("two.gif");
    let mut encoder = image::codecs::gif::GifEncoder::new(std::fs::File::create(&gif).unwrap());
    for shade in [0u8, 255] {
        let pixels = image::RgbaImage::from_pixel(4, 4, image::Rgba([shade, shade, shade, 255]));
        encoder.encode_frame(image::Frame::new(pixels)).unwrap();
    }
    drop(encoder);
    note_decode_charge(Decoding::Still(Some(ImageFormat::Bmp)), 310 * MIB);
    assert!(crate::decode_frame(&dir.path().join("missing.png"), 0).is_err());
    assert_eq!(DECODE_SHARE.get(), 0);
    crate::decode_frame(&gif, 1).unwrap();
    assert!((1..MIB).contains(&DECODE_SHARE.get()));
}

#[test]
fn the_encode_floor_is_the_charge_of_the_target_for_the_decoded_layout() {
    let layout = (image::ColorType::Rgb8, 8000, 8000);
    assert_eq!(
        encode_bytes(EncodeFormat::Png, layout.0, 8000, 8000, 1),
        960_000_000
    );
    assert_eq!(
        encode_bytes(EncodeFormat::Tiff, image::ColorType::La8, 1000, 1000, 1),
        6_000_000
    );
    assert_eq!(encode_bytes(EncodeFormat::Jpeg, layout.0, 8000, 8000, 1), 0);
    assert_eq!(encode_floor(Some(layout)), 0);
    assert_eq!(encode_floor(None), 0);
}
