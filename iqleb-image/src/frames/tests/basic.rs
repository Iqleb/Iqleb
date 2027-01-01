use super::*;

#[test]
fn a_still_image_reports_one_frame_in_every_format() {
    let dir = tempfile::tempdir().unwrap();
    for format in EncodeFormat::ALL {
        let path = still(dir.path(), format);
        assert_eq!(frame_count(&path).unwrap(), 1, "{format:?}");
        let frame = decode_frame(&path, 0).unwrap();
        let side = still_side(format);
        assert_eq!((frame.width(), frame.height()), (side, side), "{format:?}");
    }
}

#[test]
fn an_animation_reports_every_frame_and_decodes_each_one() {
    let dir = tempfile::tempdir().unwrap();
    let path = animated_gif(dir.path());
    assert_eq!(frame_count(&path).unwrap(), 3);

    for (index, expected) in [(0usize, 0usize), (1, 1), (2, 2)] {
        let frame = decode_frame(&path, index).unwrap();
        assert_eq!((frame.width(), frame.height()), (8, 8), "frame {index}");
        let (_, _, rgba) = frame.to_rgba8();
        let brightest = rgba[..3]
            .iter()
            .enumerate()
            .max_by_key(|(_, v)| **v)
            .map(|(channel, _)| channel)
            .unwrap();
        assert_eq!(brightest, expected, "frame {index} has the wrong colour");
    }
}

#[test]
fn a_gif_missing_only_its_trailer_still_counts_and_decodes_every_frame() {
    let dir = tempfile::tempdir().unwrap();
    let mut bytes = std::fs::read(animated_gif(dir.path())).unwrap();
    assert_eq!(bytes.pop(), Some(0x3b));
    let path = dir.path().join("no_trailer.gif");
    std::fs::write(&path, bytes).unwrap();
    assert_eq!(frame_count(&path).unwrap(), 3);
    let mut decoded = 0;
    decode_frames(&path, |frame| {
        frame.unwrap();
        decoded += 1;
        true
    })
    .unwrap();
    assert_eq!(decoded, 3);
}

fn with_extension(mut gif: Vec<u8>, at: usize, label: u8, blocks: &[&[u8]]) -> Vec<u8> {
    let mut extension = vec![0x21, label];
    for block in blocks {
        extension.push(block.len() as u8);
        extension.extend_from_slice(block);
    }
    extension.push(0);
    gif.splice(at..at, extension);
    gif
}

fn decoded_frames(path: &Path) -> Vec<(u32, u32, Vec<u8>)> {
    let mut frames = Vec::new();
    decode_frames(path, |frame| {
        frames.push(frame.unwrap().to_rgba8());
        true
    })
    .unwrap();
    frames
}

#[test]
fn a_gif_with_an_unregistered_extension_label_reads_like_one_with_a_comment() {
    let dir = tempfile::tempdir().unwrap();
    let base = fixture::disposal_gif();
    let trailer = base.len() - 1;
    let blocks: [&[&[u8]]; 3] = [&[], &[b"ab"], &[b"one", &[7; 255], b"x"]];
    for (name, at) in [("head", 25), ("between", 33), ("tail", trailer)] {
        for blocks in blocks {
            let control = write_named(
                dir.path(),
                "control.gif",
                &with_extension(base.clone(), at, 0xFE, blocks),
            );
            let expected = decoded_frames(&control);
            assert_eq!(expected.len(), 5);
            for label in [0x02, 0x99, 0x00, 0x80, 0xFD] {
                let bytes = with_extension(base.clone(), at, label, blocks);
                let path = write_named(dir.path(), "unknown.gif", &bytes);
                let case = format!("{name} label {label:#04x} with {} blocks", blocks.len());
                assert_eq!(frame_count(&path).unwrap(), 5, "{case}");
                assert_eq!(decoded_frames(&path), expected, "{case}");
                assert_eq!(
                    crate::decode_from_path(&path).unwrap().to_rgba8(),
                    crate::decode_from_path(&control).unwrap().to_rgba8(),
                    "{case}"
                );
                assert!(crate::read_header_from_path(&path).is_ok(), "{case}");
            }
        }
    }
}

#[test]
fn a_gif_cut_inside_an_unregistered_extension_is_still_refused() {
    let dir = tempfile::tempdir().unwrap();
    let bytes = with_extension(fixture::disposal_gif(), 25, 0x99, &[b"abcdef"]);
    for cut in [26, 27, 28, 30, 32] {
        let path = write_named(dir.path(), "cut.gif", &bytes[..cut]);
        assert!(
            matches!(
                frame_count(&path).unwrap_err(),
                ImageError::InvalidImage { .. }
            ),
            "cut at {cut}"
        );
        assert!(crate::decode_from_path(&path).is_err(), "cut at {cut}");
    }
}

#[test]
fn a_gif_cut_inside_a_frame_is_still_refused() {
    let dir = tempfile::tempdir().unwrap();
    let mut bytes = std::fs::read(animated_gif(dir.path())).unwrap();
    bytes.truncate(bytes.len() - 6);
    let path = dir.path().join("cut.gif");
    std::fs::write(&path, bytes).unwrap();
    assert!(matches!(
        frame_count(&path).unwrap_err(),
        ImageError::InvalidImage { .. }
    ));
}

#[test]
fn a_frame_past_the_end_is_a_clean_error_naming_the_count() {
    let dir = tempfile::tempdir().unwrap();
    let path = animated_gif(dir.path());
    match decode_frame(&path, 3).unwrap_err() {
        ImageError::FrameOutOfRange { index, count, .. } => {
            assert_eq!((index, count), (3, 3));
        }
        other => panic!("expected FrameOutOfRange, got {other}"),
    }

    let still = still(dir.path(), EncodeFormat::Png);
    match decode_frame(&still, 1).unwrap_err() {
        ImageError::FrameOutOfRange { index, count, .. } => {
            assert_eq!((index, count), (1, 1));
        }
        other => panic!("expected FrameOutOfRange, got {other}"),
    }
}
