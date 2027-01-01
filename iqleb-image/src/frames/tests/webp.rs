use super::*;

fn assert_inconsistent(err: ImageError) {
    assert!(
        matches!(err, ImageError::InvalidImage { .. })
            && err.to_string().contains("Inconsistent image sizes"),
        "expected an inconsistent-size refusal, got {err}"
    );
}

fn vp8_claiming(width: u16, height: u16) -> [u8; 10] {
    let [width, height] = [width, height].map(u16::to_le_bytes);
    [
        0xf0, 0xff, 0xff, 0x9d, 0x01, 0x2a, width[0], width[1], height[0], height[1],
    ]
}

fn lossy_webp(frame: &[(&[u8; 4], &[u8])]) -> Vec<u8> {
    let chunk = |name: &[u8], data: &[u8]| {
        let pad = &[0][..data.len() % 2];
        [name, &(data.len() as u32).to_le_bytes(), data, pad].concat()
    };
    let rect = [0, 0, 0, 0, 0, 0, 15, 0, 0, 15, 0, 0, 100, 0, 0, 0];
    let data: Vec<u8> = frame
        .iter()
        .flat_map(|&(name, data)| chunk(name, data))
        .collect();
    let body = [
        chunk(b"VP8X", &[2, 0, 0, 0, 15, 0, 0, 15, 0, 0]),
        chunk(b"ANIM", &[0; 6]),
        chunk(b"ANMF", &[rect.as_slice(), &data].concat()),
    ]
    .concat();
    let size = (body.len() as u32 + 4).to_le_bytes();
    [b"RIFF".as_slice(), &size, b"WEBP", &body].concat()
}

const RED_MACROBLOCK: [u8; 38] = [
    0x02, 0x00, 0x34, 0x25, 0xa0, 0x02, 0x74, 0xba, 0x01, 0xf8, 0x00, 0x03, 0xb0, 0x00, 0xfe, 0xf0,
    0xc4, 0x0b, 0xff, 0x20, 0xb9, 0x61, 0x75, 0xc8, 0xd7, 0xff, 0x20, 0x3f, 0xe4, 0x07, 0xfc, 0x80,
    0xff, 0xf8, 0xf2, 0x00, 0x00, 0x00,
];

fn gif_declaring(width: u16, height: u16) -> Vec<u8> {
    let mut gif = b"GIF89a".to_vec();
    gif.extend_from_slice(&width.to_le_bytes());
    gif.extend_from_slice(&height.to_le_bytes());
    gif.extend_from_slice(&[0x00, 0x00, 0x00]);
    gif.push(0x2c);
    gif.extend_from_slice(&[0, 0, 0, 0]);
    gif.extend_from_slice(&1u16.to_le_bytes());
    gif.extend_from_slice(&1u16.to_le_bytes());
    gif.push(0x80);
    gif.extend_from_slice(&[0, 0, 0, 255, 255, 255]);
    gif.extend_from_slice(&[0x02, 0x02, 0x44, 0x01, 0x00]);
    gif.push(0x3b);
    gif
}

#[test]
fn frames_stream_in_order_as_decode_frame_composites_them() {
    let dir = tempfile::tempdir().unwrap();
    for (name, bytes, decodable) in [
        ("disposal.gif", fixture::disposal_gif(), 5),
        ("anim.webp", fixture::animated_webp(), 4),
        (
            "squares.webp",
            fixture::webp(64, false, &moving_squares([3, 1, 1, 0])),
            4,
        ),
        ("broken.gif", fixture::gif_with_undecodable_third_frame(), 2),
    ] {
        let path = dir.path().join(name);
        std::fs::write(&path, bytes).unwrap();
        let mut streamed = Vec::new();
        let finished = decode_frames(&path, |frame| {
            streamed.push(frame.unwrap().to_rgba8());
            true
        });
        let mut replayed = Vec::new();
        let stopped = loop {
            match decode_frame(&path, replayed.len()) {
                Ok(frame) => replayed.push(frame.to_rgba8()),
                Err(error) => break error,
            }
        };
        assert_eq!(streamed.len(), decodable, "{name}");
        assert_eq!(streamed, replayed, "{name}");
        match finished {
            Ok(()) => assert!(matches!(stopped, ImageError::FrameOutOfRange { .. })),
            Err(error) => assert_eq!(error.to_string(), stopped.to_string(), "{name}"),
        }

        let mut calls = 0;
        decode_frames(&path, |_| {
            calls += 1;
            calls < 2
        })
        .unwrap();
        assert_eq!(calls, 2, "{name}");
    }

    let still = still(dir.path(), EncodeFormat::Webp);
    decode_frames(&still, |_| panic!("a still WebP streams no frames")).unwrap();
}

#[test]
fn a_webp_frame_disposed_to_the_background_leaves_no_trail() {
    let frames = webp_frames(fixture::webp(64, true, &moving_squares([3, 3, 3, 2])));
    assert_eq!(frames.len(), 4);
    for (index, frame) in frames.iter().enumerate() {
        let visible = frame
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|pixel| pixel[3] > 0)
            .count();
        assert_eq!(visible, 256, "frame {index}");
    }
    for frame in &frames[1..] {
        assert_eq!(frame[(10 * 64 + 10) * 4..][..4], [0, 0, 0, 0]);
    }

    let frames = webp_frames(fixture::webp(
        4,
        true,
        &[
            (0, 0, 4, [10, 20, 30, 255], 0),
            (0, 0, 2, [200, 100, 50, 255], 1),
            (2, 2, 2, [60, 70, 80, 255], 0),
        ],
    ));
    let corners = [0, 3, 15].map(|at| &frames[2][at * 4..][..4]);
    assert_eq!(
        corners,
        [[0, 0, 0, 0], [10, 20, 30, 255], [60, 70, 80, 255]]
    );
}

#[test]
fn a_blended_webp_frame_keeps_opaque_pixels_and_blends_like_libwebp() {
    let frames = webp_frames(fixture::webp(64, true, &moving_squares([0; 4])));
    for (index, frame) in frames.iter().enumerate() {
        let visible: Vec<_> = frame
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|pixel| pixel[3] > 0)
            .collect();
        assert_eq!(visible.len(), 256 + 252 * index, "frame {index}");
        assert!(
            visible.iter().all(|pixel| **pixel == [220, 40, 40, 255]),
            "frame {index}"
        );
    }

    let frames = webp_frames(fixture::webp(
        4,
        true,
        &[
            (0, 0, 4, [10, 20, 30, 100], 0),
            (0, 0, 2, [200, 100, 50, 200], 1),
            (0, 0, 4, [60, 70, 80, 100], 0),
        ],
    ));
    let corners: Vec<_> = frames.iter().map(|frame| &frame[..4]).collect();
    assert_eq!(
        corners,
        [[10, 20, 30, 100], [181, 92, 48, 221], [60, 70, 80, 100]]
    );
    assert_eq!(frames[2][60..], [41, 51, 61, 160]);
}

#[test]
fn a_webp_key_frame_replaces_the_canvas_like_libwebp() {
    let frames = webp_frames(fixture::webp(
        4,
        true,
        &[
            (0, 0, 2, [10, 20, 30, 255], 1),
            (0, 0, 4, [200, 100, 50, 200], 0),
        ],
    ));
    assert_eq!(frames[1][12..16], [200, 100, 50, 200]);

    let mut bytes = fixture::webp(
        4,
        true,
        &[
            (0, 0, 4, [200, 40, 40, 255], 0),
            (0, 0, 4, [40, 40, 200, 128], 0),
        ],
    );
    let second = bytes
        .windows(4)
        .rposition(|chunk| chunk == b"VP8L")
        .unwrap();
    bytes[second + 12] &= !0x10;
    assert_eq!(webp_frames(bytes)[1][..4], [40, 40, 200, 128]);
}

#[test]
fn a_webp_frame_past_the_riff_size_is_not_decoded() {
    let mut bytes = fixture::webp(4, true, &[(0, 0, 4, [200, 40, 40, 255], 0)]);
    let anmf = bytes.windows(4).position(|chunk| chunk == b"ANMF").unwrap();
    bytes.extend_from_within(anmf..);
    assert_eq!(webp_frames(bytes).len(), 1);
}

fn assert_truncated(err: ImageError) {
    assert!(matches!(err, ImageError::InvalidImage { .. }), "{err}");
    assert!(err.to_string().contains("file is truncated"), "{err}");
}

#[test]
fn an_animated_webp_cut_at_a_frame_boundary_is_refused_as_truncated() {
    let dir = tempfile::tempdir().unwrap();
    let whole = fixture::animated_webp();
    let second = whole.windows(4).rposition(|c| c == b"ANMF").unwrap();
    let path = write_webp(dir.path(), &whole[..second]);
    assert_truncated(frame_count(&path).unwrap_err());
    assert_truncated(decode_frame(&path, 0).unwrap_err());
    assert_truncated(decode_frames(&path, |_| true).unwrap_err());
    assert_truncated(crate::decode_from_path(&path).unwrap_err());
}

#[test]
fn an_intact_animated_webp_still_counts_and_decodes_every_frame() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_webp(dir.path(), &fixture::animated_webp());
    assert_eq!(frame_count(&path).unwrap(), 4);
    assert!(decode_frame(&path, 3).is_ok());
    assert!(crate::decode_from_path(&path).is_ok());
}

#[test]
fn an_animated_webp_with_bytes_after_its_riff_size_is_still_read() {
    let dir = tempfile::tempdir().unwrap();
    let bytes = [fixture::animated_webp(), vec![0xaa; 37]].concat();
    let path = write_webp(dir.path(), &bytes);
    assert_eq!(frame_count(&path).unwrap(), 4);
}

#[test]
fn a_webp_frame_reaching_past_the_canvas_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("outside.webp");
    let bytes = fixture::webp(4, true, &[(2, 2, 4, [200, 40, 40, 255], 0)]);
    std::fs::write(&path, bytes).unwrap();
    let err = decode_frames(&path, |_| true).unwrap_err();
    assert!(
        matches!(err, ImageError::InvalidImage { .. }),
        "expected InvalidImage, got {err}"
    );
}

#[test]
fn a_lossy_webp_frame_whose_vp8_header_matches_its_rectangle_decodes() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("red.webp");
    let header = [0xd0, 0x01, 0x00, 0x9d, 0x01, 0x2a, 0x10, 0x40, 0x10, 0x40];
    let red = [header.as_slice(), &RED_MACROBLOCK].concat();
    let alpha = [0; 257];
    for frame in [
        &[(b"VP8 ", red.as_slice())][..],
        &[(b"ALPH", &alpha), (b"VP8 ", &red)],
    ] {
        std::fs::write(&path, lossy_webp(frame)).unwrap();
        assert_eq!(frame_count(&path).unwrap(), 1);
        let decoded = crate::decode_from_path(&path).unwrap();
        assert_eq!((decoded.width(), decoded.height()), (16, 16));
    }
}

#[test]
fn a_webp_frame_whose_vp8_header_disagrees_with_its_rectangle_is_refused_before_decoding() {
    let dir = tempfile::tempdir().unwrap();
    let alpha = [0; 257];
    let write = |name: &str, frame: &[(&[u8; 4], &[u8])]| {
        let path = dir.path().join(name);
        std::fs::write(&path, lossy_webp(frame)).unwrap();
        path
    };
    let unknown = write(
        "unknown.webp",
        &[(b"ALPH", &alpha), (b"XXXX", &vp8_claiming(8000, 16))],
    );

    let mut errors = vec![crate::decode_from_path(&unknown).unwrap_err()];
    for path in [
        write("lossy.webp", &[(b"VP8 ", &vp8_claiming(8000, 8000))]),
        write(
            "alpha.webp",
            &[(b"ALPH", &alpha), (b"VP8 ", &vp8_claiming(16, 8000))],
        ),
    ] {
        errors.extend([
            frame_count(&path).unwrap_err(),
            decode_frame(&path, 0).unwrap_err(),
            decode_frames(&path, |_| true).unwrap_err(),
            crate::decode_from_path(&path).unwrap_err(),
        ]);
    }
    errors.into_iter().for_each(assert_inconsistent);
}

#[test]
fn a_still_webp_whose_vp8_header_disagrees_with_its_canvas_is_refused_before_decoding() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("still.webp");
    let long_vp8x = [0, 0, 0, 0, 15, 0, 0, 15, 0, 0, 0, 0];
    let body = [
        b"WEBPVP8X".as_slice(),
        &(long_vp8x.len() as u32).to_le_bytes(),
        &long_vp8x,
        b"VP8 \x0a\0\0\0",
        &vp8_claiming(8000, 8000),
    ]
    .concat();
    let size = (body.len() as u32).to_le_bytes();
    std::fs::write(&path, [b"RIFF".as_slice(), &size, &body].concat()).unwrap();

    assert_inconsistent(crate::decode_from_path(&path).unwrap_err());
    assert_inconsistent(decode_frame(&path, 0).unwrap_err());
}

#[test]
fn a_lossless_still_webp_decodes_whatever_follows_its_riff_size() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("trailing.webp");
    let mut lossless = Vec::new();
    image::codecs::webp::WebPEncoder::new_lossless(&mut lossless)
        .encode(
            &[10, 20, 30, 255].repeat(256),
            16,
            16,
            image::ExtendedColorType::Rgba8,
        )
        .unwrap();
    let body = [
        b"WEBPVP8X\x0a\0\0\0\x10\0\0\0\x0f\0\0\x0f\0\0".as_slice(),
        &lossless[12..],
    ]
    .concat();
    let past_riff = [
        b"JUNK\x02\0\0\0\0\0VP8 \x0a\0\0\0".as_slice(),
        &vp8_claiming(8000, 8000),
    ]
    .concat();
    let size = (body.len() as u32).to_le_bytes();
    std::fs::write(
        &path,
        [b"RIFF".as_slice(), &size, &body, &past_riff].concat(),
    )
    .unwrap();

    let decoded = crate::decode_from_path(&path).unwrap();
    assert_eq!((decoded.width(), decoded.height()), (16, 16));
}

#[test]
fn a_lossless_webp_is_never_read_as_a_vp8_key_frame() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("lossless.webp");
    let body = [
        b"WEBPVP8X\x0a\0\0\0\0\0\0\0\0\0\0\x74\x06\0VP8L\x0a\0\0\0".as_slice(),
        &[0x2f, 0x00, 0x00, 0x9d, 0x01, 0x2a, 0x00, 0x00, 0x00, 0x00],
    ]
    .concat();
    let size = (body.len() as u32).to_le_bytes();
    std::fs::write(&path, [b"RIFF".as_slice(), &size, &body].concat()).unwrap();

    if let Err(err) = crate::decode_from_path(&path) {
        assert!(
            !err.to_string().contains("Inconsistent image sizes"),
            "{err}"
        );
    }
}

#[test]
fn a_webp_without_alpha_composites_opaque_frames_like_libwebp() {
    let frames = webp_frames(fixture::webp(64, false, &moving_squares([3, 1, 1, 0])));
    assert_eq!(frames.len(), 4);
    for (index, frame) in frames.iter().enumerate() {
        let count = |colour: [u8; 4]| {
            frame
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|p| **p == colour)
                .count()
        };
        assert_eq!(
            (count([220, 40, 40, 255]), count([0, 0, 0, 255])),
            (256, 64 * 64 - 256),
            "frame {index}"
        );
    }
}

#[test]
fn the_decode_bomb_guard_covers_animations() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("bomb.gif");
    std::fs::write(&path, gif_declaring(30_000, 30_000)).unwrap();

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

    std::fs::write(&path, gif_declaring(40_000, 1)).unwrap();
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
