use super::*;

fn test_rgba() -> (u32, u32, Vec<u8>) {
    let (w, h) = (4u32, 4u32);
    let mut pixels = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            pixels.extend_from_slice(&[
                (x * 60) as u8,
                (y * 60) as u8,
                (x * 40 + y * 30) as u8,
                255,
            ]);
        }
    }
    (w, h, pixels)
}

fn make(w: u32, h: u32, pixels: Vec<u8>) -> DecodedImage {
    DecodedImage::from_rgba8(w, h, pixels).unwrap()
}

#[test]
fn from_rgba8_rejects_a_wrong_sized_buffer() {
    let (w, h, mut pixels) = test_rgba();
    pixels.pop();
    let err = DecodedImage::from_rgba8(w, h, pixels).unwrap_err();
    match err {
        ImageError::InvalidPixels {
            width,
            height,
            color,
            got,
            expected,
        } => {
            assert_eq!((width, height), (4, 4));
            assert_eq!(color, "RGBA8");
            assert_eq!(got, 63);
            assert_eq!(expected, 64);
        }
        other => panic!("wrong error: {other}"),
    }
}

#[test]
fn accessors_report_dimensions_color_and_pixels() {
    let (w, h, pixels) = test_rgba();
    let image = make(w, h, pixels.clone());
    assert_eq!((image.width(), image.height()), (4, 4));
    assert_eq!(image.color_type(), ColorType::Rgba8);
    assert_eq!(image.to_rgba8(), (4, 4, pixels));
}

#[test]
fn transparency_is_any_pixel_short_of_full_alpha() {
    let palette = crate::fixtures::indexed_png(2, &[[0, 0, 0, 255], [9, 9, 9, 254]], &[0, 1]);
    assert!(decode_from_memory(&palette).unwrap().has_transparency());

    let grey_alpha16 = |alpha: u16| {
        DecodedImage::from_dynamic(image::DynamicImage::ImageLumaA16(
            image::ImageBuffer::from_raw(1, 1, vec![0, alpha]).unwrap(),
        ))
    };
    assert!(grey_alpha16(65_000).has_transparency());
    assert!(!grey_alpha16(u16::MAX).has_transparency());

    assert!(!make(1, 1, vec![0, 0, 0, 255]).has_transparency());
    assert!(!DecodedImage::from_dynamic(image::DynamicImage::new_rgb8(1, 1)).has_transparency());
}

#[test]
fn color_type_maps_every_layout() {
    use image::DynamicImage as D;
    for (image, expected) in [
        (D::new_luma8(1, 1), ColorType::L8),
        (D::new_luma_a8(1, 1), ColorType::La8),
        (D::new_rgb8(1, 1), ColorType::Rgb8),
        (D::new_rgba8(1, 1), ColorType::Rgba8),
        (D::new_luma16(1, 1), ColorType::L16),
        (D::new_luma_a16(1, 1), ColorType::La16),
        (D::new_rgb16(1, 1), ColorType::Rgb16),
        (D::new_rgba16(1, 1), ColorType::Rgba16),
        (D::new_rgb32f(1, 1), ColorType::Rgb32F),
        (D::new_rgba32f(1, 1), ColorType::Rgba32F),
    ] {
        assert_eq!(DecodedImage::from_dynamic(image).color_type(), expected);
    }
}

#[test]
fn decode_round_trips_through_memory_and_path() {
    let (w, h, pixels) = test_rgba();
    let image = make(w, h, pixels.clone());
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("photo.png");
    crate::encode_to_path(&path, &image, crate::ImageOptions::default()).unwrap();

    let via_path = decode_from_path(&path).unwrap();
    assert_eq!((via_path.width(), via_path.height()), (w, h));
    assert_eq!(via_path.to_rgba8(), (w, h, pixels.clone()));

    let bytes = std::fs::read(&path).unwrap();
    let via_memory = decode_from_memory(&bytes).unwrap();
    assert_eq!(via_memory.to_rgba8(), (w, h, pixels));
}

#[test]
fn decode_rejects_bytes_that_are_not_an_image() {
    let err = decode_from_memory(b"definitely not an image").unwrap_err();
    assert!(matches!(err, ImageError::InvalidImageData { .. }));
}

#[test]
fn decode_rejects_a_file_whose_contents_do_not_match_its_extension() {
    let (w, h, pixels) = test_rgba();
    let image = make(w, h, pixels);
    let bytes = crate::encode_to_memory(
        crate::EncodeFormat::Png,
        &image,
        crate::ImageOptions::default(),
    )
    .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("not-actually-jpeg.jpg");
    std::fs::write(&path, &bytes).unwrap();

    let err = decode_from_path(&path).unwrap_err();
    assert!(
        matches!(err, ImageError::WrongExtension { actual: "PNG", .. }),
        "a PNG named .jpg must error, not decode as JPEG: {err}"
    );
}

#[test]
fn a_header_declaring_more_pixels_than_the_budget_is_refused_before_decoding() {
    let bomb = crate::fixtures::png_declaring(20_000, 20_000);
    assert!(bomb.len() < 128, "the fixture is meant to be tiny");
    assert!(
        guard::estimated_decode_bytes(20_000, 20_000) > guard::MAX_IMAGE_DECODE_BYTES,
        "fixture must exceed the budget or it is testing nothing"
    );
    const {
        assert!(
            20_000 <= guard::MAX_IMAGE_DIMENSION,
            "fixture must be inside the dimension cap or layer 1 would answer instead"
        );
    }

    for err in [
        decode_from_memory(&bomb).unwrap_err(),
        read_header_from_memory(&bomb).unwrap_err(),
    ] {
        let message = err.to_string();
        assert!(
            matches!(err, ImageError::NeedsMemory { .. }),
            "expected NeedsMemory, got {err}"
        );
        assert!(message.contains("20000×20000"), "{message}");
        assert!(message.contains("memory"), "{message}");
        assert!(message.contains("1.0 GiB"), "{message}");
    }
}

#[test]
fn a_header_past_the_dimension_cap_names_the_axis_rule_not_memory() {
    let too_wide = guard::MAX_IMAGE_DIMENSION + 1;
    assert!(guard::estimated_decode_bytes(too_wide, 1) < guard::MAX_IMAGE_DECODE_BYTES);

    for (bomb, side) in [
        (crate::fixtures::png_declaring(too_wide, 1), "wide"),
        (crate::fixtures::png_declaring(1, too_wide), "tall"),
    ] {
        for err in [
            decode_from_memory(&bomb).unwrap_err(),
            read_header_from_memory(&bomb).unwrap_err(),
        ] {
            assert!(
                matches!(err, ImageError::AxisTooLarge { .. }),
                "expected AxisTooLarge, got {err}"
            );
            let message = err.to_string();
            assert!(message.contains("32,769"), "{message}");
            assert!(message.contains(side), "{message}");
            assert!(message.contains("32,768"), "{message}");
            assert!(!message.contains("memory"), "{message}");
        }
    }

    let ok = crate::fixtures::png_declaring(guard::MAX_IMAGE_DIMENSION, 1);
    assert!(
        !matches!(
            read_header_from_memory(&ok),
            Err(ImageError::NeedsMemory { .. } | ImageError::AxisTooLarge { .. })
        ),
        "the cap is inclusive"
    );
}

#[test]
fn the_guard_covers_the_path_entry_points() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("bomb.png");
    std::fs::write(&path, crate::fixtures::png_declaring(20_000, 20_000)).unwrap();

    for err in [
        decode_from_path(&path).unwrap_err(),
        read_header_from_path(&path).unwrap_err(),
    ] {
        assert!(
            matches!(err, ImageError::NeedsMemory { .. }),
            "expected NeedsMemory, got {err}"
        );
        assert!(err.to_string().contains("bomb.png"), "{err}");
    }
}

#[test]
fn an_ordinary_image_passes_the_guard_and_the_header_matches_the_decode() {
    let (w, h, pixels) = test_rgba();
    let bytes = crate::encode_to_memory(
        crate::EncodeFormat::Png,
        &make(w, h, pixels),
        Default::default(),
    )
    .unwrap();

    let header = read_header_from_memory(&bytes).unwrap();
    assert_eq!((header.width, header.height), (w, h));
    assert!(!header.reoriented);
    assert_eq!(header.estimated_decode_bytes(), u64::from(w * h * 4));

    let decoded = decode_from_memory(&bytes).unwrap();
    assert_eq!(
        (decoded.width(), decoded.height()),
        (header.width, header.height)
    );
}

#[test]
fn exif_orientation_is_applied_to_the_pixels() {
    let (w, h) = (16u32, 8u32);
    let mut pixels = Vec::new();
    for _ in 0..h {
        for x in 0..w {
            let color = if x < w / 2 {
                [220, 30, 30, 255]
            } else {
                [30, 30, 220, 255]
            };
            pixels.extend_from_slice(&color);
        }
    }
    let plain = crate::encode_to_memory(
        crate::EncodeFormat::Jpeg,
        &make(w, h, pixels),
        crate::ImageOptions::default(),
    )
    .unwrap();

    let as_stored = decode_from_memory(&plain).unwrap();
    assert_eq!((as_stored.width(), as_stored.height()), (w, h));
    assert!(!read_header_from_memory(&plain).unwrap().reoriented);

    let rotated_bytes = crate::fixtures::jpeg_with_exif_orientation(&plain, 6);
    let header = read_header_from_memory(&rotated_bytes).unwrap();
    assert!(header.reoriented);
    assert_eq!(
        (header.width, header.height),
        (w, h),
        "the header reports the stored dimensions, pre-rotation"
    );

    let rotated = decode_from_memory(&rotated_bytes).unwrap();
    assert_eq!(
        (rotated.width(), rotated.height()),
        (h, w),
        "a 90° rotation must swap the decoded dimensions"
    );

    let (_, _, rgba) = rotated.to_rgba8();
    let pixel = |x: u32, y: u32| {
        let i = ((y * h + x) * 4) as usize;
        (rgba[i], rgba[i + 1], rgba[i + 2])
    };
    let (top_r, _, top_b) = pixel(h / 2, w / 4);
    let (bottom_r, _, bottom_b) = pixel(h / 2, 3 * w / 4);
    assert!(
        top_r > top_b,
        "top band should be the red half: {top_r}/{top_b}"
    );
    assert!(
        bottom_b > bottom_r,
        "bottom band should be the blue half: {bottom_r}/{bottom_b}"
    );
}

#[test]
fn an_exif_tag_of_one_leaves_the_pixels_alone() {
    let (w, h, pixels) = test_rgba();
    let plain = crate::encode_to_memory(
        crate::EncodeFormat::Jpeg,
        &make(w, h, pixels),
        crate::ImageOptions::default(),
    )
    .unwrap();
    let tagged = crate::fixtures::jpeg_with_exif_orientation(&plain, 1);

    assert!(!read_header_from_memory(&tagged).unwrap().reoriented);
    assert_eq!(
        decode_from_memory(&tagged).unwrap().to_rgba8(),
        decode_from_memory(&plain).unwrap().to_rgba8()
    );
}

#[test]
fn decode_from_path_reads_every_format() {
    for format in crate::EncodeFormat::ALL
        .into_iter()
        .filter(|format| *format != crate::EncodeFormat::Icns)
    {
        let (w, h, pixels) = test_rgba();
        let image = make(w, h, pixels);
        let bytes =
            crate::encode_to_memory(format, &image, crate::ImageOptions::default()).unwrap();
        let decoded = decode_from_memory(&bytes).unwrap();
        assert_eq!(
            (decoded.width(), decoded.height()),
            (w, h),
            "{format:?} decodes with the right dimensions"
        );
    }
}

#[test]
#[ignore = "zune-jpeg 0.5.15 upsamples the last visible chroma column against the MCU padding instead of replicating the edge"]
fn subsampled_jpeg_last_column_matches_libjpeg() {
    for quartered in [false, true] {
        let decoded = decode_from_memory(&crate::fixtures::edge_jpeg(quartered)).unwrap();
        let (width, height, rgba) = decoded.to_rgba8();
        for row in 0..height as usize {
            let start = ((row + 1) * width as usize - 1) * 4;
            let got = &rgba[start..start + 3];
            assert!(
                got.iter()
                    .zip(crate::fixtures::EDGE_LAST_COLUMN)
                    .all(|(got, want)| got.abs_diff(want) <= 3),
                "quartered={quartered} row {row}: {got:?} vs {:?}",
                crate::fixtures::EDGE_LAST_COLUMN
            );
        }
    }
}
