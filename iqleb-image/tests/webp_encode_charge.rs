mod support {
    pub mod counting_allocator;
    pub mod encode_charge;
}

use std::io::Cursor;
use std::sync::atomic::Ordering;
use std::sync::Mutex;

use image::{ColorType, DynamicImage};
use iqleb_image::guard::{webp_encode_bytes, webp_output_allowance_bytes};
use iqleb_image::{encode, DecodedImage, EncodeFormat, ImageOptions};
use support::counting_allocator::Counting;
use support::encode_charge::{canvas, follow, noise, refusal, write, MIB, SHARE, SLACK};

static SERIAL: Mutex<()> = Mutex::new(());

#[global_allocator]
static ALLOCATOR: Counting = Counting;

const LAYOUTS: [(ColorType, u64); 10] = [
    (ColorType::L8, 9),
    (ColorType::La8, 10),
    (ColorType::Rgb8, 11),
    (ColorType::Rgba8, 8),
    (ColorType::L16, 10),
    (ColorType::La16, 12),
    (ColorType::Rgb16, 14),
    (ColorType::Rgba16, 16),
    (ColorType::Rgb32F, 20),
    (ColorType::Rgba32F, 24),
];

#[test]
fn a_canvas_over_the_limit_is_refused_before_the_encoder_allocates() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    follow(100 * MIB, None);
    let image = canvas(ColorType::L8, 4096, 4096);
    let (peak, result) = write(EncodeFormat::Webp, &image);
    refusal(result.unwrap_err());
    assert!(peak < SLACK, "the refusal allocated {peak} bytes");
}

#[test]
fn every_layout_converts_at_its_charge_and_is_refused_one_byte_below() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    for (color, _) in LAYOUTS {
        let image = canvas(color, 96, 40);
        let charge = webp_encode_bytes(color, 96, 40, 1);
        follow(charge, None);
        assert!(
            write(EncodeFormat::Webp, &image).1.is_ok(),
            "{color:?} at its charge"
        );
        follow(charge - 1, None);
        let (_, result) = write(EncodeFormat::Webp, &image);
        refusal(result.expect_err(&format!("{color:?} one below its charge")));
    }
}

#[test]
fn each_layout_is_charged_its_measured_peak() {
    for (color, per_pixel) in LAYOUTS {
        assert_eq!(
            webp_encode_bytes(color, 1000, 1000, 1),
            1_000_000 * per_pixel,
            "{color:?}"
        );
    }
}

#[test]
fn a_second_copy_of_the_source_adds_only_the_source_bytes() {
    assert_eq!(
        webp_encode_bytes(ColorType::Rgba32F, 1000, 1000, 2),
        40_000_000
    );
}

#[test]
fn a_nan_holding_floating_point_image_is_charged_for_its_zeroed_copy() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let once = webp_encode_bytes(ColorType::Rgba32F, 64, 64, 1);
    follow(once, None);
    let clean = canvas(ColorType::Rgba32F, 64, 64);
    assert!(write(EncodeFormat::Webp, &clean).1.is_ok());
    let mut samples = vec![0.5f32; 64 * 64 * 4];
    samples[0] = f32::NAN;
    let buffer = image::ImageBuffer::from_raw(64, 64, samples).unwrap();
    let holding = DecodedImage::from_dynamic(DynamicImage::ImageRgba32F(buffer));
    refusal(write(EncodeFormat::Webp, &holding).1.unwrap_err());
    follow(webp_encode_bytes(ColorType::Rgba32F, 64, 64, 2), None);
    assert!(write(EncodeFormat::Webp, &holding).1.is_ok());
}

#[test]
fn a_lowered_budget_refuses_and_names_the_setting_that_allows_it() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    follow(200 * MIB, None);
    let image = canvas(ColorType::L8, 8192, 4096);
    let (max_alloc, message) = refusal(write(EncodeFormat::Webp, &image).1.unwrap_err());
    assert_eq!(max_alloc, "200.0 MiB");
    assert_eq!(
        message,
        "writing a 8192×4096 L8 image as WebP needs 288.0 MiB of working memory, above the \
         200.0 MiB limit; IQLEB_MEMORY_BUDGET_MB=288 or more would allow it"
    );
    follow(288 * MIB, None);
    assert!(write(EncodeFormat::Webp, &image).1.is_ok());
}

#[test]
fn an_address_space_limit_binds_and_the_refusal_names_ulimit() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let needed = webp_encode_bytes(ColorType::L8, 4096, 2048, 1)
        + webp_output_allowance_bytes(ColorType::L8, 4096, 2048);
    let overhead = 256 * MIB;
    follow(u64::MAX, Some(needed + overhead));
    let image = canvas(ColorType::L8, 4096, 2048);
    assert!(write(EncodeFormat::Webp, &image).1.is_ok());
    follow(u64::MAX, Some(needed + overhead - 1));
    let (_, message) = refusal(write(EncodeFormat::Webp, &image).1.unwrap_err());
    assert_eq!(
        message,
        format!(
            "writing a 4096×2048 L8 image as WebP needs 88.0 MiB of working memory, above the \
             88.0 MiB limit; raising the address-space limit (ulimit -v) to {} KiB or more \
             would allow it",
            (needed + overhead).div_ceil(1024)
        )
    );
}

#[test]
fn an_address_space_shortfall_does_not_blame_a_budget_that_fits_the_charge() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let charge = webp_encode_bytes(ColorType::L8, 4096, 2048, 1);
    let needed = charge + webp_output_allowance_bytes(ColorType::L8, 4096, 2048);
    follow(charge, Some(needed + 256 * MIB - 1));
    let image = canvas(ColorType::L8, 4096, 2048);
    let (_, message) = refusal(write(EncodeFormat::Webp, &image).1.unwrap_err());
    assert!(!message.contains("IQLEB_MEMORY_BUDGET_MB"), "{message}");
    assert!(message.contains("ulimit -v"), "{message}");
}

#[test]
fn a_webp_encode_of_a_flat_canvas_peaks_at_its_charge_and_no_lower() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    follow(u64::MAX, None);
    const SIDE: u32 = 512;
    let pixels = (SIDE * SIDE) as usize;
    for (color, per_pixel) in LAYOUTS {
        let image = canvas(color, SIDE, SIDE);
        let held = pixels * usize::from(color.bytes_per_pixel());
        let (peak, result) = write(EncodeFormat::Webp, &image);
        result.unwrap();
        let charged = per_pixel as usize * pixels;
        assert!(held + peak <= charged + SLACK, "{color:?}");
        assert!(held + peak + pixels >= charged, "{color:?}");
    }
}

#[test]
fn a_webp_encode_of_incompressible_pixels_adds_only_its_output_buffer_to_the_charge() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    follow(u64::MAX, None);
    const SIDE: u32 = 512;
    let pixels = (SIDE * SIDE) as usize;
    for (color, per_pixel) in LAYOUTS {
        for alpha_noise in [false, true] {
            let image = noise(color, SIDE, alpha_noise);
            let held = pixels * usize::from(color.bytes_per_pixel());
            let (peak, result) = write(EncodeFormat::Webp, &image);
            let output = result.unwrap() as usize;
            let charged = per_pixel as usize * pixels;
            assert!(
                held + peak <= charged + 3 * output + SLACK,
                "{color:?} {alpha_noise}"
            );
        }
    }
}

#[test]
fn a_webp_encode_that_fits_writes_the_same_bytes_as_before() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let image = noise(ColorType::Rgb8, 128, false);
    follow(u64::MAX, None);
    let mut unlimited = Cursor::new(Vec::new());
    encode(
        EncodeFormat::Webp,
        &image,
        ImageOptions::default(),
        &mut unlimited,
    )
    .unwrap();
    follow(webp_encode_bytes(ColorType::Rgb8, 128, 128, 1), None);
    let mut limited = Cursor::new(Vec::new());
    encode(
        EncodeFormat::Webp,
        &image,
        ImageOptions::default(),
        &mut limited,
    )
    .unwrap();
    assert_eq!(unlimited.into_inner(), limited.into_inner());
}

#[test]
fn the_header_reservation_covers_every_layout() {
    let header = iqleb_image::ImageHeader {
        width: 1000,
        height: 1000,
        reoriented: false,
    };
    for (color, _) in &LAYOUTS {
        assert!(
            header.estimated_webp_encode_bytes() >= webp_encode_bytes(*color, 1000, 1000, 1),
            "{color:?}"
        );
    }
}

#[test]
fn the_charge_of_a_canvas_past_the_pixel_range_saturates() {
    assert_eq!(
        webp_encode_bytes(ColorType::L8, u32::MAX, u32::MAX, 1),
        u64::MAX
    );
}

#[test]
fn an_address_space_limit_below_the_fixed_overhead_refuses_every_image() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    follow(u64::MAX, Some(100 * MIB));
    let image = canvas(ColorType::L8, 1, 1);
    let (max_alloc, message) = refusal(write(EncodeFormat::Webp, &image).1.unwrap_err());
    assert_eq!(max_alloc, "0 B");
    assert!(message.contains("ulimit -v"), "{message}");
}

#[test]
fn a_job_whose_charge_fits_the_whole_budget_is_admitted_whatever_its_share() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let charge = webp_encode_bytes(ColorType::L8, 4096, 1024, 1);
    assert_eq!(charge, 36 * MIB);
    let image = canvas(ColorType::L8, 4096, 1024);
    follow(charge, None);
    SHARE.store(charge / 4, Ordering::SeqCst);
    assert!(write(EncodeFormat::Webp, &image).1.is_ok());
    follow(charge - 1, None);
    SHARE.store(charge / 4, Ordering::SeqCst);
    let (max_alloc, message) = refusal(write(EncodeFormat::Webp, &image).1.unwrap_err());
    assert_eq!(max_alloc, "36.0 MiB");
    assert!(
        message.ends_with("; IQLEB_MEMORY_BUDGET_MB=36 or more would allow it"),
        "{message}"
    );
}

#[test]
fn the_output_allowance_is_a_byte_per_channel_and_one_more_per_pixel() {
    for (color, channels) in [
        (ColorType::L8, 1),
        (ColorType::La16, 2),
        (ColorType::Rgb8, 3),
        (ColorType::Rgba32F, 4),
    ] {
        assert_eq!(
            webp_output_allowance_bytes(color, 1000, 1000),
            1_000_000 * (channels + 1),
            "{color:?}"
        );
    }
}

#[test]
fn a_budget_and_an_address_space_limit_that_are_both_short_are_both_named() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let charge = webp_encode_bytes(ColorType::L8, 4096, 1024, 1);
    let needed = charge + webp_output_allowance_bytes(ColorType::L8, 4096, 1024);
    let image = canvas(ColorType::L8, 4096, 1024);
    follow(charge - 1, Some(needed + 256 * MIB - 1));
    let (_, message) = refusal(write(EncodeFormat::Webp, &image).1.unwrap_err());
    assert!(
        message.ends_with(&format!(
            "; IQLEB_MEMORY_BUDGET_MB={} together with an address-space limit (ulimit -v) of {} KiB or more would allow it",
            needed.div_ceil(MIB),
            (needed + 256 * MIB).div_ceil(1024)
        )),
        "{message}"
    );
}
