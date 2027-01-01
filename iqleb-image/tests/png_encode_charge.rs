mod support {
    pub mod counting_allocator;
    pub mod encode_charge;
}

use std::io::Cursor;
use std::sync::atomic::Ordering;
use std::sync::Mutex;

use image::ColorType;
use iqleb_image::guard::{
    bmp_encode_bytes, capped_jpeg_encode_bytes, png_encode_bytes, tiff_encode_bytes,
};
use iqleb_image::{encode, EncodeFormat, ImageOptions, PngPreset};
use support::counting_allocator::Counting;
use support::encode_charge::{
    canvas, follow, noise, refusal, write, write_with, MIB, SHARE, SLACK,
};

static SERIAL: Mutex<()> = Mutex::new(());

#[global_allocator]
static ALLOCATOR: Counting = Counting;

const PNG_LAYOUTS: [(ColorType, u64, u64); 10] = [
    (ColorType::L8, 1, 5),
    (ColorType::La8, 2, 9),
    (ColorType::Rgb8, 3, 15),
    (ColorType::Rgba8, 4, 23),
    (ColorType::L16, 2, 11),
    (ColorType::La16, 4, 27),
    (ColorType::Rgb16, 6, 38),
    (ColorType::Rgba16, 8, 42),
    (ColorType::Rgb32F, 12, 50),
    (ColorType::Rgba32F, 16, 58),
];

const JPEG_CAPPED_WORKING: u64 = 13;

fn capped(limit: u64) -> ImageOptions {
    ImageOptions::default().with_max_bytes(Some(limit)).unwrap()
}

const PRESETS: [Option<PngPreset>; 3] = [None, Some(PngPreset::Default), Some(PngPreset::Best)];

fn preset(preset: Option<PngPreset>) -> ImageOptions {
    ImageOptions::default().with_png_preset(preset)
}

#[test]
fn a_png_canvas_over_the_limit_is_refused_before_the_encoder_allocates() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    follow(100 * MIB, None);
    let image = canvas(ColorType::L8, 8192, 4096);
    let (peak, result) = write(EncodeFormat::Png, &image);
    refusal(result.unwrap_err());
    assert!(peak < SLACK, "the refusal allocated {peak} bytes");
}

#[test]
fn every_png_layout_converts_at_its_charge_and_is_refused_one_byte_below() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    for (color, _, per_pixel) in PNG_LAYOUTS {
        let image = canvas(color, 96, 40);
        let charge = 96 * 40 * per_pixel;
        follow(charge, None);
        assert!(
            write(EncodeFormat::Png, &image).1.is_ok(),
            "{color:?} at its charge"
        );
        follow(charge - 1, None);
        refusal(
            write(EncodeFormat::Png, &image)
                .1
                .expect_err(&format!("{color:?} one below its charge")),
        );
    }
}

#[test]
fn the_png_charge_covers_incompressible_pixels_at_every_preset() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    follow(u64::MAX, None);
    const SIDE: u32 = 512;
    let pixels = (SIDE * SIDE) as usize;
    for (color, held, per_pixel) in PNG_LAYOUTS {
        let image = noise(color, SIDE, true);
        for choice in PRESETS {
            let (peak, result) = write_with(EncodeFormat::Png, &image, preset(choice));
            result.unwrap();
            assert!(
                pixels * held as usize + peak <= pixels * per_pixel as usize + SLACK,
                "{color:?} {choice:?}"
            );
        }
    }
}

#[test]
fn incompressible_png_pixels_exceed_twice_the_decoded_reserve_in_every_layout() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    follow(u64::MAX, None);
    const SIDE: u32 = 512;
    let pixels = (SIDE * SIDE) as usize;
    for (color, held, _) in PNG_LAYOUTS {
        let image = noise(color, SIDE, true);
        let (peak, result) = write(EncodeFormat::Png, &image);
        result.unwrap();
        assert!(peak > 2 * held as usize * pixels, "{color:?} {peak}");
    }
}

#[test]
fn a_lowered_budget_refuses_a_png_and_names_the_setting_that_allows_it() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    follow(100 * MIB, None);
    let image = canvas(ColorType::Rgb8, 4096, 2048);
    let (max_alloc, message) = refusal(write(EncodeFormat::Png, &image).1.unwrap_err());
    assert_eq!(max_alloc, "100.0 MiB");
    assert_eq!(
        message,
        "writing a 4096×2048 Rgb8 image as PNG needs 120.0 MiB of working memory, above the \
         100.0 MiB limit; IQLEB_MEMORY_BUDGET_MB=120 or more would allow it"
    );
    follow(120 * MIB, None);
    assert!(write(EncodeFormat::Png, &image).1.is_ok());
}

#[test]
fn an_address_space_limit_binds_a_png_at_its_charge_plus_the_overhead() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let needed = 4096 * 2048 * 15;
    let overhead = 256 * MIB;
    let image = canvas(ColorType::Rgb8, 4096, 2048);
    follow(u64::MAX, Some(needed + overhead));
    assert!(write(EncodeFormat::Png, &image).1.is_ok());
    follow(u64::MAX, Some(needed + overhead - 1));
    let (_, message) = refusal(write(EncodeFormat::Png, &image).1.unwrap_err());
    assert!(message.contains("ulimit -v"), "{message}");
    assert!(!message.contains("IQLEB_MEMORY_BUDGET_MB"), "{message}");
}

#[test]
fn a_png_job_whose_charge_fits_the_whole_budget_is_admitted_whatever_its_share() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let charge = 4096 * 1024 * 5;
    let image = canvas(ColorType::L8, 4096, 1024);
    follow(charge, None);
    SHARE.store(charge / 4, Ordering::SeqCst);
    assert!(write(EncodeFormat::Png, &image).1.is_ok());
    follow(charge - 1, None);
    SHARE.store(charge / 4, Ordering::SeqCst);
    let (max_alloc, message) = refusal(write(EncodeFormat::Png, &image).1.unwrap_err());
    assert_eq!(max_alloc, "20.0 MiB");
    assert!(
        message.ends_with("; IQLEB_MEMORY_BUDGET_MB=20 or more would allow it"),
        "{message}"
    );
}

#[test]
fn a_png_that_fits_is_written_with_the_same_bytes_whatever_the_budget() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let image = noise(ColorType::Rgb8, 128, true);
    for choice in PRESETS {
        follow(u64::MAX, None);
        let mut unlimited = Cursor::new(Vec::new());
        encode(EncodeFormat::Png, &image, preset(choice), &mut unlimited).unwrap();
        follow(128 * 128 * 15, None);
        let mut limited = Cursor::new(Vec::new());
        encode(EncodeFormat::Png, &image, preset(choice), &mut limited).unwrap();
        assert_eq!(unlimited.into_inner(), limited.into_inner(), "{choice:?}");
    }
}

#[test]
fn a_capped_jpeg_converts_at_its_charge_and_is_refused_one_byte_below() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    for (color, held, _) in PNG_LAYOUTS {
        let image = canvas(color, 96, 40);
        let charge = 96 * 40 * (held + JPEG_CAPPED_WORKING);
        let options = capped(u64::MAX / 8);
        follow(charge, None);
        assert!(
            write_with(EncodeFormat::Jpeg, &image, options).1.is_ok(),
            "{color:?} at its charge"
        );
        follow(charge - 1, None);
        refusal(
            write_with(EncodeFormat::Jpeg, &image, options)
                .1
                .expect_err(&format!("{color:?} one below its charge")),
        );
    }
}

#[test]
fn a_capped_jpeg_is_charged_five_times_a_small_limit_instead_of_the_pixel_rate() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let image = canvas(ColorType::Rgb8, 4096, 2048);
    let limit = 1_000_000u64;
    let charge = 4096 * 2048 * 3 + 5 * limit;
    follow(charge, None);
    assert!(write_with(EncodeFormat::Jpeg, &image, capped(limit))
        .1
        .is_ok());
    follow(charge - 1, None);
    refusal(
        write_with(EncodeFormat::Jpeg, &image, capped(limit))
            .1
            .unwrap_err(),
    );
}

#[test]
fn a_lowered_budget_refuses_a_capped_jpeg_and_names_the_setting_that_allows_it() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    follow(100 * MIB, None);
    let image = canvas(ColorType::Rgb8, 4096, 2048);
    let (max_alloc, message) = refusal(
        write_with(EncodeFormat::Jpeg, &image, capped(u64::MAX / 8))
            .1
            .unwrap_err(),
    );
    assert_eq!(max_alloc, "100.0 MiB");
    assert_eq!(
        message,
        "writing a 4096×2048 Rgb8 image as JPEG needs 128.0 MiB of working memory, above the \
         100.0 MiB limit; IQLEB_MEMORY_BUDGET_MB=128 or more would allow it"
    );
}

#[test]
fn a_capped_jpeg_peak_stays_within_its_charge() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    follow(u64::MAX, None);
    const SIDE: u32 = 512;
    let pixels = (SIDE * SIDE) as usize;
    for (color, held, _) in PNG_LAYOUTS {
        let image = noise(color, SIDE, true);
        let (peak, result) = write_with(EncodeFormat::Jpeg, &image, capped(u64::MAX / 8));
        result.unwrap();
        assert!(
            pixels * held as usize + peak <= pixels * (held + JPEG_CAPPED_WORKING) as usize + SLACK,
            "{color:?}"
        );
    }
}

#[test]
fn an_uncapped_jpeg_stays_within_twice_the_decoded_reserve() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    follow(1, None);
    const SIDE: u32 = 512;
    let pixels = (SIDE * SIDE) as usize;
    for (color, held, _) in PNG_LAYOUTS {
        let image = noise(color, SIDE, true);
        let (peak, result) = write(EncodeFormat::Jpeg, &image);
        result.unwrap();
        assert!(
            peak <= 2 * held as usize * pixels + SLACK,
            "{color:?} {peak}"
        );
    }
}

const BMP_LAYOUTS: [(ColorType, u64); 10] = [
    (ColorType::L8, 1),
    (ColorType::La8, 6),
    (ColorType::Rgb8, 3),
    (ColorType::Rgba8, 4),
    (ColorType::L16, 3),
    (ColorType::La16, 8),
    (ColorType::Rgb16, 9),
    (ColorType::Rgba16, 12),
    (ColorType::Rgb32F, 15),
    (ColorType::Rgba32F, 20),
];

const TIFF_LAYOUTS: [(ColorType, u64); 10] = [
    (ColorType::L8, 1),
    (ColorType::La8, 6),
    (ColorType::Rgb8, 3),
    (ColorType::Rgba8, 4),
    (ColorType::L16, 2),
    (ColorType::La16, 12),
    (ColorType::Rgb16, 6),
    (ColorType::Rgba16, 8),
    (ColorType::Rgb32F, 12),
    (ColorType::Rgba32F, 16),
];

fn layouts_of(format: EncodeFormat) -> [(ColorType, u64); 10] {
    if format == EncodeFormat::Bmp {
        BMP_LAYOUTS
    } else {
        TIFF_LAYOUTS
    }
}

#[test]
fn every_bmp_and_tiff_layout_converts_at_its_charge_and_is_refused_one_byte_below() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    for format in [EncodeFormat::Bmp, EncodeFormat::Tiff] {
        for (color, per_pixel) in layouts_of(format) {
            let image = canvas(color, 96, 40);
            let charge = 96 * 40 * per_pixel;
            follow(charge, None);
            assert!(
                write(format, &image).1.is_ok(),
                "{format:?} {color:?} at its charge"
            );
            follow(charge - 1, None);
            refusal(
                write(format, &image)
                    .1
                    .expect_err(&format!("{format:?} {color:?} one below its charge")),
            );
        }
    }
}

#[test]
fn the_bmp_and_tiff_charge_covers_the_peak_of_incompressible_pixels() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    follow(u64::MAX, None);
    const SIDE: u32 = 512;
    let pixels = (SIDE * SIDE) as usize;
    for format in [EncodeFormat::Bmp, EncodeFormat::Tiff] {
        for (color, per_pixel) in layouts_of(format) {
            let image = noise(color, SIDE, true);
            let (peak, result) = write(format, &image);
            result.unwrap();
            assert!(
                pixels * usize::from(color.bytes_per_pixel()) + peak
                    <= pixels * per_pixel as usize + SLACK,
                "{format:?} {color:?}"
            );
        }
    }
}

#[test]
fn a_lowered_budget_refuses_a_bmp_and_a_tiff_and_names_the_setting_that_allows_it() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let image = canvas(ColorType::Rgba32F, 2048, 2048);
    for (format, label, needed) in [
        (EncodeFormat::Bmp, "BMP", 80),
        (EncodeFormat::Tiff, "TIFF", 64),
    ] {
        follow((needed - 1) * MIB, None);
        let (max_alloc, message) = refusal(write(format, &image).1.unwrap_err());
        assert_eq!(max_alloc, format!("{}.0 MiB", needed - 1));
        assert_eq!(
            message,
            format!(
                "writing a 2048×2048 Rgba32F image as {label} needs {needed}.0 MiB of working \
                 memory, above the {}.0 MiB limit; IQLEB_MEMORY_BUDGET_MB={needed} or more \
                 would allow it",
                needed - 1
            )
        );
        follow(needed * MIB, None);
        assert!(write(format, &image).1.is_ok(), "{format:?}");
    }
}

#[test]
fn a_bmp_and_a_tiff_that_fit_are_written_with_the_same_bytes_whatever_the_budget() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    for format in [EncodeFormat::Bmp, EncodeFormat::Tiff] {
        let image = noise(ColorType::La16, 128, true);
        follow(u64::MAX, None);
        let mut unlimited = Cursor::new(Vec::new());
        encode(format, &image, ImageOptions::default(), &mut unlimited).unwrap();
        follow(128 * 128 * 12, None);
        let mut limited = Cursor::new(Vec::new());
        encode(format, &image, ImageOptions::default(), &mut limited).unwrap();
        assert_eq!(unlimited.into_inner(), limited.into_inner(), "{format:?}");
    }
}

#[test]
fn each_png_layout_is_charged_its_documented_rate() {
    for (color, _, per_pixel) in PNG_LAYOUTS {
        assert_eq!(
            png_encode_bytes(color, 1000, 1000, 1),
            1_000_000 * per_pixel,
            "{color:?}"
        );
    }
}

#[test]
fn each_bmp_and_tiff_layout_is_charged_its_documented_rate() {
    for (color, per_pixel) in BMP_LAYOUTS {
        assert_eq!(
            bmp_encode_bytes(color, 1000, 1000, 1),
            1_000_000 * per_pixel,
            "{color:?}"
        );
    }
    for (color, per_pixel) in TIFF_LAYOUTS {
        assert_eq!(
            tiff_encode_bytes(color, 1000, 1000, 1),
            1_000_000 * per_pixel,
            "{color:?}"
        );
    }
}

#[test]
fn a_second_copy_of_the_source_adds_only_the_source_bytes_to_a_png_charge() {
    assert_eq!(
        png_encode_bytes(ColorType::Rgba32F, 1000, 1000, 2),
        1_000_000 * 74
    );
}

#[test]
fn the_capped_jpeg_charge_is_the_smaller_of_the_pixel_rate_and_five_times_the_limit() {
    assert_eq!(
        capped_jpeg_encode_bytes(ColorType::Rgb8, 1000, 1000, 1, u64::MAX),
        1_000_000 * 16
    );
    assert_eq!(
        capped_jpeg_encode_bytes(ColorType::Rgb8, 1000, 1000, 1, 1000),
        1_000_000 * 3 + 5000
    );
}

#[test]
fn the_charges_of_a_canvas_past_the_pixel_range_saturate() {
    assert_eq!(
        png_encode_bytes(ColorType::L8, u32::MAX, u32::MAX, 1),
        u64::MAX
    );
    assert_eq!(
        capped_jpeg_encode_bytes(ColorType::L8, u32::MAX, u32::MAX, 1, u64::MAX),
        u64::MAX
    );
}

#[test]
fn the_header_reservation_covers_every_png_layout() {
    let header = iqleb_image::ImageHeader {
        width: 1000,
        height: 1000,
        reoriented: false,
    };
    for (color, _, _) in &PNG_LAYOUTS {
        assert!(
            header.estimated_png_encode_bytes() >= png_encode_bytes(*color, 1000, 1000, 1),
            "{color:?}"
        );
        assert!(
            header.estimated_bmp_encode_bytes() >= bmp_encode_bytes(*color, 1000, 1000, 1),
            "{color:?}"
        );
        assert!(
            header.estimated_tiff_encode_bytes() >= tiff_encode_bytes(*color, 1000, 1000, 1),
            "{color:?}"
        );
    }
}
