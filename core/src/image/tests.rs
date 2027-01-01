use super::*;
use crate::{convert, ConvertOptions};

#[test]
fn a_supplied_frame_decides_the_target_size_check_not_the_file_header() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("anim.webp");
    std::fs::write(&input, &animations(3)[0].1).unwrap();
    let wide = DecodedImage::from_rgba8(20_000, 1, vec![0; 80_000]).unwrap();
    supply(&input, wide);
    let output = dir.path().join("out.webp");
    assert!(check_target_dimensions(&input, &output, OutputFormat::Webp).is_err());
    FRAME.take();
    assert!(check_target_dimensions(&input, &output, OutputFormat::Webp).is_ok());
}

fn animations(frames: u8) -> Vec<(&'static str, Vec<u8>)> {
    let colour = |i: u8| [i * 20, 255 - i * 20, i, 255];
    vec![
        (
            "anim.webp",
            animation_fixtures::webp(
                4,
                true,
                &(0..frames)
                    .map(|i| (0, 0, 4, colour(i), 0))
                    .collect::<Vec<_>>(),
            ),
        ),
        (
            "anim.png",
            animation_fixtures::apng_with_disposals(
                8,
                6,
                &(0..frames)
                    .map(|i| ([0, 0, 8, 6], 0, 0, colour(i)))
                    .collect::<Vec<_>>(),
            ),
        ),
    ]
}

#[test]
fn a_page_all_fan_out_neither_rereads_a_header_nor_redecodes_a_frame() {
    let dir = tempfile::tempdir().unwrap();
    for frames in [3u8, 10] {
        for (name, bytes) in animations(frames) {
            let input = dir.path().join(name);
            std::fs::write(&input, bytes).unwrap();
            for to in [OutputFormat::Png, OutputFormat::Webp] {
                let items: Vec<usize> = (0..usize::from(frames)).collect();
                HEADER_READS.set(0);
                STANDALONE_DECODES.set(0);
                let results = map_frames(
                    &items,
                    1,
                    |_| Some(input.as_path()),
                    |&index| {
                        let header = header_size(&input).unwrap();
                        let size = if name == "anim.webp" { (4, 4) } else { (8, 6) };
                        assert_eq!((header.width, header.height), size);
                        let options = ConvertOptions {
                            to,
                            sheet: Some(SheetSelector::Index(index)),
                            ..Default::default()
                        };
                        convert(
                            &input,
                            &dir.path().join(format!("{index}.out")),
                            &options,
                            |_| {},
                        )
                        .is_ok()
                    },
                );
                assert!(results.iter().all(|ok| *ok), "{name} {frames} {to:?}");
                assert_eq!(HEADER_READS.get(), 0, "{name} {frames} {to:?}");
                assert_eq!(STANDALONE_DECODES.get(), 0, "{name} {frames} {to:?}");
            }
        }
    }
}
