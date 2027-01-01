use super::*;

fn composed_frames(width: usize, height: usize, frames: &[fixture::ApngFrame]) -> Vec<Vec<u8>> {
    let paint = |canvas: &mut Vec<u8>, rect: [u32; 4], colour: [u8; 4]| {
        for y in rect[1] as usize..(rect[1] + rect[3]) as usize {
            for x in rect[0] as usize..(rect[0] + rect[2]) as usize {
                canvas[(y * width + x) * 4..][..4].copy_from_slice(&colour);
            }
        }
    };
    let mut canvas = vec![0u8; width * height * 4];
    let mut composed = Vec::new();
    for (index, &(rect, dispose, _, colour)) in frames.iter().enumerate() {
        let before = canvas.clone();
        paint(&mut canvas, rect, colour);
        composed.push(canvas.clone());
        match dispose {
            1 => paint(&mut canvas, rect, [0; 4]),
            2 if index == 0 => paint(&mut canvas, rect, [0; 4]),
            2 => canvas = before,
            _ => {}
        }
    }
    composed
}

fn decoded_apng(width: u32, height: u32, frames: &[fixture::ApngFrame]) -> Vec<Vec<u8>> {
    decoded_bytes(&fixture::apng_with_disposals(width, height, frames))
}

fn decoded_bytes(bytes: &[u8]) -> Vec<Vec<u8>> {
    let dir = tempfile::tempdir().unwrap();
    let path = write_png(dir.path(), "chain.png", bytes);
    let mut decoded = Vec::new();
    decode_frames(&path, |frame| {
        decoded.push(frame.unwrap().to_rgba8().2);
        true
    })
    .unwrap();
    decoded
}

#[test]
fn an_apng_frame_after_a_previous_frame_keeps_the_earlier_background_disposal() {
    let frames = [
        ([0, 0, 6, 4], 1, 0, [255, 0, 0, 255]),
        ([0, 0, 6, 4], 2, 0, [0, 255, 0, 255]),
        ([1, 1, 2, 2], 0, 0, [0, 0, 255, 255]),
    ];

    let decoded = decoded_apng(6, 4, &frames);

    assert_eq!(decoded, composed_frames(6, 4, &frames));
    assert_eq!(decoded[2][..4], [0, 0, 0, 0]);
}

#[test]
fn every_apng_dispose_chain_composes_as_the_specification_says() {
    for first in 0..3 {
        for second in 0..3 {
            for third in 0..3 {
                let frames = [
                    ([0, 0, 6, 4], first, 0, [255, 0, 0, 255]),
                    ([1, 1, 4, 2], second, 0, [0, 255, 0, 255]),
                    ([2, 0, 3, 3], third, 0, [0, 0, 255, 255]),
                ];
                assert_eq!(
                    decoded_apng(6, 4, &frames),
                    composed_frames(6, 4, &frames),
                    "dispose chain {first}{second}{third}"
                );
            }
        }
    }
}

fn over(source: [u8; 4], backdrop: [u32; 4]) -> [u8; 4] {
    let [source_alpha, backdrop_alpha] = [u32::from(source[3]), backdrop[3]];
    let alpha = 255 * source_alpha + backdrop_alpha * (255 - source_alpha);
    let mut pixel = [0u8; 4];
    for channel in 0..3 {
        let premultiplied = 255 * u32::from(source[channel]) * source_alpha
            + backdrop[channel] * backdrop_alpha * (255 - source_alpha);
        pixel[channel] = ((premultiplied + alpha / 2) / alpha) as u8;
    }
    pixel[3] = ((alpha + 127) / 255) as u8;
    pixel
}

#[test]
fn apng_blend_over_composes_partial_alpha_as_the_specification_says() {
    let frames = [
        ([0, 0, 6, 4], 1, 1, [220, 40, 121, 150]),
        ([0, 0, 3, 2], 0, 0, [31, 61, 201, 255]),
        ([3, 0, 3, 2], 0, 1, [220, 40, 121, 150]),
        ([1, 0, 4, 4], 0, 1, [251, 11, 91, 100]),
    ];
    let mut canvas = [[0u8; 4]; 24];
    let mut expected = Vec::new();
    for &([x, y, width, height], dispose, blend, colour) in &frames {
        for row in y..y + height {
            for column in x..x + width {
                let pixel = &mut canvas[(row * 6 + column) as usize];
                *pixel = if blend == 0 || pixel[3] == 0 {
                    colour
                } else {
                    over(colour, pixel.map(u32::from))
                };
            }
        }
        expected.push(canvas.concat());
        if dispose == 1 {
            canvas = [[0u8; 4]; 24];
        }
    }

    assert_eq!(decoded_apng(6, 4, &frames), expected);
    assert_eq!(expected[0][..4], [220, 40, 121, 150]);
    assert_eq!(expected[3][4..8], [117, 41, 158, 255]);
    assert_eq!(expected[3][12..16], [236, 25, 105, 191]);
    assert_eq!(expected[3][52..56], [251, 11, 91, 100]);
}

#[test]
fn apng_blend_over_an_empty_canvas_keeps_the_source_pixel() {
    let frames = [([0, 0, 1, 1], 0, 1, [174, 177, 232, 101])];
    assert_eq!(decoded_apng(1, 1, &frames), [vec![174, 177, 232, 101]]);
}

#[test]
fn apng_blend_over_an_empty_canvas_keeps_every_partial_alpha_pixel() {
    for alpha in 1..255u8 {
        for step in 0..16u8 {
            let colour = [
                step.wrapping_mul(17).wrapping_add(alpha),
                alpha.wrapping_mul(7).wrapping_add(step),
                255 - step.wrapping_mul(13),
                alpha,
            ];
            let frames = [([0, 0, 1, 1], 0, 1, colour)];
            assert_eq!(decoded_apng(1, 1, &frames), [colour.to_vec()], "{colour:?}");
        }
    }
}

#[test]
fn apng_blend_over_a_translucent_backdrop_uses_integer_arithmetic() {
    let mut state = 12345u32;
    let mut next = || {
        state = state.wrapping_mul(1664525).wrapping_add(1013904223);
        (state >> 24) as u8
    };
    for _ in 0..200 {
        let backdrop = [next(), next(), next(), next().max(1)];
        let source = [next(), next(), next(), next().max(1)];
        let frames = [([0, 0, 1, 1], 0, 0, backdrop), ([0, 0, 1, 1], 0, 1, source)];
        let decoded = decoded_apng(1, 1, &frames);
        assert_eq!(
            decoded[1],
            over(source, backdrop.map(u32::from)),
            "{backdrop:?} {source:?}"
        );
    }
}

fn widened(frames: &[fixture::ApngFrame]) -> Vec<fixture::WideApngFrame> {
    frames
        .iter()
        .map(|&(rect, dispose, blend, colour)| {
            (rect, dispose, blend, colour.map(|v| u16::from(v) * 257))
        })
        .collect()
}

#[test]
fn a_16_bit_apng_of_every_colour_type_opens_with_its_high_bytes() {
    let samples = [0x8080, 0x00ff, 0xff00, 0x7fff];
    let cases: [(u8, [u8; 4]); 4] = [
        (0, [0x80, 0x80, 0x80, 255]),
        (4, [0x80, 0x80, 0x80, 0x00]),
        (2, [0x80, 0x00, 0xff, 255]),
        (6, [0x80, 0x00, 0xff, 0x7f]),
    ];
    let dir = tempfile::tempdir().unwrap();
    for (colour_type, pixel) in cases {
        let frame = ([0, 0, 3, 2], 0, 0, samples);
        let bytes = fixture::apng_wide(3, 2, colour_type, &[frame, frame]);
        let path = write_png(dir.path(), "wide.png", &bytes);
        let expected = pixel.repeat(6);

        assert_eq!(frame_count(&path).unwrap(), 2, "type {colour_type}");
        for index in 0..2 {
            let decoded = decode_frame(&path, index).unwrap().to_rgba8();
            assert_eq!(decoded.2, expected, "type {colour_type} frame {index}");
        }
        assert_eq!(
            decoded_bytes(&bytes),
            vec![expected; 2],
            "type {colour_type}"
        );
    }
}

#[test]
fn a_16_bit_apng_composes_exactly_like_the_same_8_bit_apng() {
    for first in 0..3 {
        for second in 0..3 {
            for blend in 0..2 {
                let frames = [
                    ([0, 0, 6, 4], first, 0, [255, 0, 0, 255]),
                    ([1, 1, 4, 2], second, blend, [0, 255, 0, 128]),
                    ([2, 0, 3, 3], 0, blend, [0, 0, 255, 90]),
                ];
                let wide = fixture::apng_wide(6, 4, 6, &widened(&frames));
                assert_eq!(
                    decoded_bytes(&wide),
                    decoded_apng(6, 4, &frames),
                    "dispose {first}{second} blend {blend}"
                );
            }
        }
    }
}

#[test]
fn a_16_bit_apng_dispose_chain_composes_as_the_specification_says() {
    for first in 0..3 {
        for second in 0..3 {
            for third in 0..3 {
                let frames = [
                    ([0, 0, 6, 4], first, 0, [255, 0, 0, 255]),
                    ([1, 1, 4, 2], second, 0, [0, 255, 0, 255]),
                    ([2, 0, 3, 3], third, 0, [0, 0, 255, 255]),
                ];
                let wide = fixture::apng_wide(6, 4, 6, &widened(&frames));
                assert_eq!(
                    decoded_bytes(&wide),
                    composed_frames(6, 4, &frames),
                    "dispose chain {first}{second}{third}"
                );
            }
        }
    }
}

#[test]
fn a_16_bit_apng_frame_outside_its_canvas_is_refused_cleanly() {
    let dir = tempfile::tempdir().unwrap();
    let frames = [([0, 0, 4, 4], 0, 0, [1; 4]), ([3, 3, 4, 4], 0, 0, [1; 4])];
    let path = write_png(
        dir.path(),
        "outside.png",
        &fixture::apng_wide(4, 4, 6, &frames),
    );

    assert!(matches!(
        frame_count(&path).unwrap_err(),
        ImageError::InvalidImage { .. }
    ));
}

#[test]
fn a_hostile_16_bit_apng_is_refused_without_panicking() {
    let dir = tempfile::tempdir().unwrap();
    let first = ([0, 0, 4, 4], 0, 0, [7; 4]);
    for rect in [
        [0, 0, 0, 0],
        [0, 0, 0, 2],
        [u32::MAX, 0, 2, 2],
        [0, u32::MAX, 2, 2],
        [3, 3, 2, 2],
        [0, 0, 5, 4],
        [0, 0, 4, 5],
    ] {
        let bytes = fixture::apng_wide(4, 4, 6, &[first, (rect, 0, 0, [7; 4])]);
        let path = write_png(dir.path(), "hostile.png", &bytes);
        assert!(matches!(
            frame_count(&path).unwrap_err(),
            ImageError::InvalidImage { .. }
        ));
    }
    let bytes = fixture::apng_wide(4, 4, 6, &[first, first]);
    for length in 0..bytes.len() {
        let path = write_png(dir.path(), "cut.png", &bytes[..length]);
        for refused in [
            frame_count(&path).is_err(),
            decode_frames(&path, |_| true).is_err(),
        ] {
            assert!(refused || bytes.len() - length <= 12, "{length}");
        }
    }
    for at in 0..bytes.len() {
        for value in [0, 1, 0x7f, 0xff] {
            let mut mutated = bytes.clone();
            mutated[at] = value;
            let path = write_png(dir.path(), "flip.png", &mutated);
            let _ = frame_count(&path);
            let _ = decode_frames(&path, |_| true);
        }
    }
}

#[test]
fn a_still_16_bit_png_stays_16_bit() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("still16.png");
    image::DynamicImage::ImageRgba16(image::ImageBuffer::from_pixel(
        3,
        2,
        image::Rgba([0x1234, 0x5678, 0x9abc, 0xffff]),
    ))
    .save(&path)
    .unwrap();

    assert_eq!(frame_count(&path).unwrap(), 1);
    assert_eq!(
        decode_frame(&path, 0).unwrap().color_type(),
        crate::ColorType::Rgba16
    );
    assert_eq!(
        crate::decode_from_path(&path).unwrap().color_type(),
        crate::ColorType::Rgba16
    );
}

#[test]
fn the_default_image_of_a_16_bit_apng_stays_16_bit() {
    let dir = tempfile::tempdir().unwrap();
    let frame = ([0, 0, 3, 2], 0, 0, [0x1234, 0x5678, 0x9abc, 0xffff]);
    let path = write_png(
        dir.path(),
        "wide.png",
        &fixture::apng_wide(3, 2, 6, &[frame, frame]),
    );

    assert_eq!(
        crate::decode_from_path(&path).unwrap().color_type(),
        crate::ColorType::Rgba16
    );
}

#[test]
fn every_apng_frame_carries_the_files_colour_profile() {
    let dir = tempfile::tempdir().unwrap();
    let mut profile = vec![7u8; 200];
    profile[..4].copy_from_slice(&200u32.to_be_bytes());
    profile[36..40].copy_from_slice(b"acsp");
    let path = write_png(
        dir.path(),
        "tagged.png",
        &fixture::apng_with_profile(&profile),
    );
    assert_eq!(
        decode_frame(&path, 1).unwrap().icc_profile(),
        Some(&profile[..])
    );
    let mut seen = Vec::new();
    decode_frames(&path, |frame| {
        seen.push(frame.unwrap().icc_profile().map(<[u8]>::to_vec));
        true
    })
    .unwrap();
    assert_eq!(seen, vec![Some(profile); 3]);
}

fn oriented_apng_cases() -> Vec<(String, Vec<u8>, Orientation)> {
    let rect_frames: [fixture::ApngFrame; 3] = [
        ([0, 0, 4, 2], 0, 0, [255, 0, 0, 255]),
        ([0, 0, 2, 1], 0, 0, [0, 255, 0, 255]),
        ([2, 1, 2, 1], 2, 1, [0, 0, 255, 128]),
    ];
    let wide_frames: [fixture::WideApngFrame; 2] = [
        ([0, 0, 4, 2], 0, 0, [65535, 0, 0, 65535]),
        ([0, 0, 2, 1], 0, 0, [0, 65535, 0, 65535]),
    ];
    let mut cases = Vec::new();
    for (label, plain) in [
        ("8-bit", fixture::apng_with_disposals(4, 2, &rect_frames)),
        ("16-bit", fixture::apng_wide(4, 2, 6, &wide_frames)),
    ] {
        for code in 1..=8u16 {
            let orientation = Orientation::from_exif(code as u8).unwrap();
            for after in [false, true] {
                let chunk = crate::fixtures::exif_chunk(code);
                let bytes = if after {
                    crate::fixtures::with_chunk(&plain, &chunk, true)
                } else {
                    let at = plain.windows(4).position(|w| w == b"fcTL").unwrap() - 4;
                    [&plain[..at], &chunk, &plain[at..]].concat()
                };
                let name = format!("{label} orientation {code} after={after}");
                cases.push((name, bytes, orientation));
            }
        }
    }
    cases
}

fn unoriented_twin(bytes: &[u8]) -> Vec<u8> {
    let at = bytes.windows(4).position(|w| w == b"eXIf").unwrap() - 4;
    let length = u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
    [&bytes[..at], &bytes[at + 12 + length..]].concat()
}

#[test]
fn every_apng_frame_honors_the_exif_orientation() {
    let dir = tempfile::tempdir().unwrap();
    for (name, bytes, orientation) in oriented_apng_cases() {
        let path = write_png(dir.path(), "oriented.png", &bytes);
        let plain = write_png(dir.path(), "plain.png", &unoriented_twin(&bytes));
        let mut expected = Vec::new();
        decode_frames(&plain, |frame| {
            let (width, height, pixels) = frame.unwrap().to_rgba8();
            let mut image = DynamicImage::ImageRgba8(
                image::RgbaImage::from_raw(width, height, pixels).unwrap(),
            );
            image.apply_orientation(orientation);
            let image = image.into_rgba8();
            expected.push((image.width(), image.height(), image.into_raw()));
            true
        })
        .unwrap();
        let header = crate::read_header_from_path(&path).unwrap();
        for (index, frame) in expected.iter().enumerate() {
            let swapped = header.reoriented && (5..=8).contains(&orientation.to_exif());
            let shown = if swapped {
                (header.height, header.width)
            } else {
                (header.width, header.height)
            };
            assert_eq!((frame.0, frame.1), shown, "{name}");
            assert_eq!(
                &decode_frame(&path, index).unwrap().to_rgba8(),
                frame,
                "{name}"
            );
        }
        let mut streamed = Vec::new();
        decode_frames(&path, |frame| {
            streamed.push(frame.unwrap().to_rgba8());
            true
        })
        .unwrap();
        assert_eq!(streamed, expected, "{name} streamed");
    }
}

#[test]
fn every_animated_webp_frame_honors_the_exif_orientation() {
    let dir = tempfile::tempdir().unwrap();
    for (orientation, (width, height), order) in fixture::ORIENTED_WEBP_CASES {
        let path = write_webp(dir.path(), &fixture::oriented_webp(orientation));
        let expected: Vec<_> = fixture::ORIENTED_WEBP_FRAMES
            .iter()
            .map(|frame| {
                let pixels: Vec<u8> = order.iter().flat_map(|&at| frame[at]).collect();
                (width, height, pixels)
            })
            .collect();

        let control = crate::decode_from_path(&path).unwrap();
        assert_eq!((control.width(), control.height()), (width, height));
        assert_eq!(frame_count(&path).unwrap(), 2);
        for (index, frame) in expected.iter().enumerate() {
            let decoded = decode_frame(&path, index).unwrap().to_rgba8();
            assert_eq!(&decoded, frame, "orientation {orientation} frame {index}");
        }
        let mut streamed = Vec::new();
        decode_frames(&path, |frame| {
            streamed.push(frame.unwrap().to_rgba8());
            true
        })
        .unwrap();
        assert_eq!(streamed, expected, "orientation {orientation} streamed");
    }
}

#[test]
fn a_long_orientation_behaves_like_the_short_one_in_every_container() {
    let dir = tempfile::tempdir().unwrap();
    let gradient = DecodedImage::from_rgba8(
        16,
        8,
        (0..16 * 8 * 4).map(|i| (i * 7 % 251) as u8).collect(),
    )
    .unwrap();
    let encoded =
        |format| crate::encode_to_memory(format, &gradient, ImageOptions::default()).unwrap();
    let jpeg = encoded(EncodeFormat::Jpeg);
    let still = encoded(EncodeFormat::Png);
    let rect: [fixture::ApngFrame; 2] = [
        ([0, 0, 4, 2], 0, 0, [255, 0, 0, 255]),
        ([0, 0, 2, 1], 0, 0, [0, 255, 0, 255]),
    ];
    let apng = fixture::apng_with_disposals(4, 2, &rect);
    let decoded = |bytes: &[u8]| {
        let path = write_png(dir.path(), "probe", bytes);
        let mut frames = vec![crate::decode_from_memory(bytes).unwrap().to_rgba8()];
        let _ = decode_frames(&path, |frame| {
            frames.push(frame.unwrap().to_rgba8());
            true
        });
        frames
    };
    let containers = |tiff: &[u8]| -> Vec<(&'static str, Vec<u8>)> {
        let png = |bytes: &[u8], prefix: &[u8], after: bool| {
            let payload = [prefix, tiff].concat();
            crate::fixtures::with_chunk(
                bytes,
                &crate::fixtures::png_chunk(b"eXIf", &payload),
                after,
            )
        };
        let before_fctl = |chunk: Vec<u8>| {
            let at = apng.windows(4).position(|w| w == b"fcTL").unwrap() - 4;
            [&apng[..at], &chunk, &apng[at..]].concat()
        };
        vec![
            ("jpeg", crate::fixtures::jpeg_with_tiff(&jpeg, tiff)),
            ("png before", png(&still, b"", false)),
            ("png before prefixed", png(&still, b"Exif\0\0", false)),
            ("png after", png(&still, b"", true)),
            ("png after prefixed", png(&still, b"Exif\0\0", true)),
            ("webp still", fixture::still_webp_with_exif(tiff)),
            (
                "webp still prefixed",
                fixture::still_webp_with_exif(&[b"Exif\0\0", tiff].concat()),
            ),
            ("webp animated", fixture::animated_webp_with_exif(tiff)),
            (
                "apng before",
                before_fctl(crate::fixtures::png_chunk(b"eXIf", tiff)),
            ),
            (
                "apng after",
                crate::fixtures::with_chunk(
                    &apng,
                    &crate::fixtures::png_chunk(b"eXIf", tiff),
                    true,
                ),
            ),
        ]
    };
    for big in [false, true] {
        for value in [0u32, 1, 2, 3, 4, 5, 6, 7, 8, 9, 65535, u32::MAX] {
            let short = containers(&crate::fixtures::orientation_tiff(
                value.min(65535),
                false,
                big,
            ));
            let long = containers(&crate::fixtures::orientation_tiff(value, true, big));
            for ((name, short), (_, long)) in short.iter().zip(&long) {
                assert_eq!(
                    decoded(long),
                    decoded(short),
                    "{name} value {value} big_endian {big}"
                );
            }
        }
    }
    let swapped = decoded(&containers(&crate::fixtures::orientation_tiff(6, true, false))[0].1);
    assert_eq!((swapped[0].0, swapped[0].1), (8, 16));
}

#[test]
fn an_exif_prefix_does_not_hide_the_orientation_of_a_webp() {
    let dir = tempfile::tempdir().unwrap();
    for orientation in 2..=8 {
        let bare = write_webp(dir.path(), &fixture::oriented_webp(orientation));
        let expected = decode_frame(&bare, 0).unwrap().to_rgba8();
        let prefixed = write_webp(
            dir.path(),
            &fixture::oriented_webp_with_exif_prefix(orientation, b"Exif\0\0"),
        );
        let inspected = crate::decode_from_path(&prefixed).unwrap();
        assert_eq!(
            (inspected.width(), inspected.height()),
            (expected.0, expected.1)
        );
        assert_eq!(decode_frame(&prefixed, 0).unwrap().to_rgba8(), expected);
        let mut streamed = Vec::new();
        decode_frames(&prefixed, |frame| {
            streamed.push(frame.unwrap().to_rgba8());
            true
        })
        .unwrap();
        assert_eq!(streamed[0], expected, "orientation {orientation}");

        let still_bare = write_webp(dir.path(), &fixture::oriented_still_webp(orientation, &[]));
        let still_expected = crate::decode_from_path(&still_bare).unwrap().to_rgba8();
        let still_prefixed = write_webp(
            dir.path(),
            &fixture::oriented_still_webp(orientation, b"Exif\0\0"),
        );
        assert_eq!(
            crate::decode_from_path(&still_prefixed).unwrap().to_rgba8(),
            still_expected,
            "still orientation {orientation}"
        );
        assert_eq!(
            (still_expected.0, still_expected.1),
            (expected.0, expected.1)
        );
    }
}

fn dominant_channel(image: &DecodedImage) -> usize {
    let (_, _, rgba) = image.to_rgba8();
    (0..3).max_by_key(|&c| rgba[c]).unwrap()
}

#[test]
fn an_apng_reports_every_frame_and_selects_them_by_index() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_png(dir.path(), "spinner.png", &fixture::apng());

    assert_eq!(frame_count(&path).unwrap(), 3);
    for (index, channel) in [(0, 0), (1, 1), (2, 2)] {
        let frame = decode_frame(&path, index).unwrap();
        assert_eq!((frame.width(), frame.height()), (8, 8));
        assert_eq!(dominant_channel(&frame), channel);
    }
    match decode_frame(&path, 3).unwrap_err() {
        ImageError::FrameOutOfRange { index, count, .. } => assert_eq!((index, count), (3, 3)),
        other => panic!("expected FrameOutOfRange, got {other}"),
    }
}

#[test]
fn apng_frames_stream_in_order_and_match_single_frame_decoding() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_png(dir.path(), "spinner.png", &fixture::apng());

    let mut streamed = Vec::new();
    decode_frames(&path, |frame| {
        streamed.push(frame.unwrap());
        true
    })
    .unwrap();

    assert_eq!(streamed.len(), 3);
    for (index, frame) in streamed.iter().enumerate() {
        assert_eq!(
            frame.to_rgba8(),
            decode_frame(&path, index).unwrap().to_rgba8()
        );
    }
}

#[test]
fn a_still_png_keeps_one_frame_and_streams_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("still.png");
    encode_to_path(&path, &flat(8, [200, 10, 10, 255]), ImageOptions::default()).unwrap();

    assert_eq!(frame_count(&path).unwrap(), 1);
    assert_eq!(decode_frame(&path, 0).unwrap().width(), 8);
    let mut streamed = 0;
    decode_frames(&path, |_| {
        streamed += 1;
        true
    })
    .unwrap();
    assert_eq!(streamed, 0);
}

#[test]
fn an_apng_whose_default_image_is_not_animated_counts_only_the_animation() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_png(
        dir.path(),
        "hidden.png",
        &fixture::apng_with_hidden_default_image(),
    );

    assert_eq!(frame_count(&path).unwrap(), 3);
    assert_eq!(dominant_channel(&decode_frame(&path, 0).unwrap()), 0);
}

#[test]
fn the_decode_bomb_guard_covers_animated_png() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_png(
        dir.path(),
        "bomb.png",
        &fixture::apng_declaring(30_000, 30_000),
    );

    for err in [
        frame_count(&path).unwrap_err(),
        decode_frame(&path, 0).unwrap_err(),
        decode_frames(&path, |_| true).unwrap_err(),
    ] {
        assert!(
            matches!(err, ImageError::NeedsMemory { .. }),
            "expected NeedsMemory, got {err}"
        );
    }

    let path = write_png(dir.path(), "strip.png", &fixture::apng_declaring(1, 40_000));
    for err in [
        frame_count(&path).unwrap_err(),
        decode_frame(&path, 0).unwrap_err(),
        decode_frames(&path, |_| true).unwrap_err(),
    ] {
        assert!(
            matches!(err, ImageError::AxisTooLarge { .. }),
            "expected AxisTooLarge, got {err}"
        );
    }
}
