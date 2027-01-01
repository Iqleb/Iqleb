use super::{animation_fixtures, make_test_image, tiff_fixtures, write_tiff_fixture};
use crate::common::options::options_for;
use iqleb_core::{convert, inspect, ConvertOptions, OutputFormat};
use std::path::Path;

fn make_animated_gif(dir: &Path) -> std::path::PathBuf {
    use image::codecs::gif::GifEncoder;
    use image::Frame;

    let path = dir.join("anim.gif");
    let file = std::fs::File::create(&path).expect("create gif");
    let mut encoder = GifEncoder::new(file);
    for colour in [[220u8, 30, 30, 255], [30, 220, 30, 255], [30, 30, 220, 255]] {
        let mut buffer = image::RgbaImage::new(8, 8);
        for pixel in buffer.pixels_mut() {
            *pixel = image::Rgba(colour);
        }
        encoder
            .encode_frame(Frame::new(buffer))
            .expect("encode frame");
    }
    drop(encoder);
    path
}

fn dominant_channel(path: &Path) -> usize {
    let (_, _, rgba) = iqleb_image::decode_from_path(path)
        .expect("decode")
        .to_rgba8();
    rgba[..3]
        .iter()
        .enumerate()
        .max_by_key(|(_, v)| **v)
        .map(|(channel, _)| channel)
        .expect("a non-empty pixel")
}

#[test]
fn frame_count_distinguishes_a_still_image_from_an_animation() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(
        iqleb_core::frame_count(&make_test_image(dir.path())).unwrap(),
        1
    );
    assert_eq!(
        iqleb_core::frame_count(&make_animated_gif(dir.path())).unwrap(),
        3
    );
    assert_eq!(
        iqleb_core::frame_count(&write_tiff_fixture(
            dir.path(),
            "scan.tiff",
            tiff_fixtures::multipage_tiff(),
        ))
        .unwrap(),
        3
    );
}

#[test]
fn multipage_tiff_inspects_defaults_and_selects_through_the_frame_abstraction() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_tiff_fixture(dir.path(), "scan.tiff", tiff_fixtures::multipage_tiff());

    let info = inspect(&input, None).expect("multi-page TIFF inspects");
    assert_eq!(info.image.as_ref().unwrap().frames, 3);
    assert_eq!(
        (
            info.image.as_ref().unwrap().width,
            info.image.as_ref().unwrap().height
        ),
        (2, 1),
        "inspection dimensions continue to describe the default first page"
    );
    assert!(info.notes.iter().any(|note| note.contains("--page all")));

    let default_output = dir.path().join("default.png");
    let report = convert(
        &input,
        &default_output,
        &options_for(OutputFormat::Png),
        |_| {},
    )
    .expect("default TIFF page converts");
    assert!(report.notes.iter().any(|note| note.contains("3 frames")));
    assert_eq!(
        iqleb_image::decode_from_path(&default_output)
            .unwrap()
            .to_rgba8(),
        tiff_fixtures::expected_page(0)
    );

    let selected_output = dir.path().join("selected.png");
    let report = convert(
        &input,
        &selected_output,
        &ConvertOptions {
            to: OutputFormat::Png,
            sheet: Some(iqleb_core::SheetSelector::Index(1)),
            ..Default::default()
        },
        |_| {},
    )
    .expect("selected TIFF page converts");
    assert!(report.notes.is_empty());
    assert_eq!(
        iqleb_image::decode_from_path(&selected_output)
            .unwrap()
            .to_rgba8(),
        tiff_fixtures::expected_page(1),
        "selected page keeps its own Orientation=6 transform"
    );
}

#[test]
fn a_tiff_converts_page_by_page_and_refuses_only_its_unsupported_pages() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_tiff_fixture(dir.path(), "variants.tiff", tiff_fixtures::variant_pages());
    let pages = tiff_fixtures::VARIANT_PAGES;
    assert_eq!(iqleb_core::frame_count(&input).unwrap(), pages);

    let info = inspect(&input, None).expect("the first page inspects and every page counts");
    assert_eq!(info.image.as_ref().unwrap().frames, pages);

    let report = convert(
        &input,
        &dir.path().join("default.png"),
        &options_for(OutputFormat::Png),
        |_| {},
    )
    .expect("the default conversion reads only the first page");
    assert!(
        report
            .notes
            .iter()
            .any(|note| note.contains(&format!("{pages} frames"))),
        "{:?}",
        report.notes
    );

    for index in 0..pages {
        let single = write_tiff_fixture(
            dir.path(),
            &format!("variant-{index}.tiff"),
            tiff_fixtures::variant_page(index),
        );
        for (source, sheet, page) in [
            (
                &input,
                Some(iqleb_core::SheetSelector::Index(index)),
                index + 1,
            ),
            (&single, None, 1),
        ] {
            let output = dir.path().join(format!(
                "{}-{index}.png",
                source.file_stem().unwrap().display()
            ));
            let converted = convert(
                source,
                &output,
                &ConvertOptions {
                    to: OutputFormat::Png,
                    sheet,
                    ..Default::default()
                },
                |_| {},
            );
            match (converted, tiff_fixtures::expected_variant(index)) {
                (Ok(_), Ok(expected)) => assert_eq!(
                    iqleb_image::decode_from_path(&output).unwrap().to_rgba8(),
                    expected,
                    "variant {index}"
                ),
                (Err(error), Err(named)) => {
                    let fields = error.fields();
                    assert_eq!(error.kind(), "read-failed", "{error}");
                    for field in [
                        ("detailTag", "tiff-page-unsupported".to_string()),
                        ("page", page.to_string()),
                        ("innerMessage", named.to_string()),
                    ] {
                        assert!(fields.contains(&field), "{error}");
                    }
                    assert!(!output.exists(), "{}", output.display());
                }
                (converted, expected) => panic!(
                    "variant {index}: converted {:?}, expected {expected:?}",
                    converted.map(|_| ()).map_err(|e| e.to_string())
                ),
            }
        }

        let inspected = inspect(&single, None);
        match tiff_fixtures::expected_variant(index) {
            Ok((width, height, _)) => {
                let image = inspected.expect("a decodable page inspects").image.unwrap();
                assert_eq!(
                    (image.width, image.height, image.frames),
                    (width, height, 1)
                );
            }
            Err(_) => assert_eq!(inspected.unwrap_err().kind(), "read-failed"),
        }
    }
}

#[test]
fn unsafe_or_broken_later_tiff_pages_keep_existing_error_kinds() {
    let dir = tempfile::tempdir().unwrap();
    for (name, bytes, pages) in [
        (
            "truncated.tiff",
            tiff_fixtures::truncated_later_ifd_tiff(),
            2,
        ),
        ("cycle.tiff", tiff_fixtures::cyclic_ifd_tiff(), 2),
        ("outside.tiff", tiff_fixtures::out_of_file_ifd_tiff(), 1),
    ] {
        let input = write_tiff_fixture(dir.path(), name, bytes);
        assert_eq!(iqleb_core::frame_count(&input).unwrap(), pages, "{name}");
    }

    let oversized = write_tiff_fixture(
        dir.path(),
        "oversized.tiff",
        tiff_fixtures::oversized_later_page_tiff(),
    );
    let error = iqleb_core::frame_count(&oversized).unwrap_err();
    assert_eq!(error.kind(), "needs-memory", "{error}");
}

#[test]
fn converting_an_animation_keeps_the_first_frame_and_notes_it() {
    let dir = tempfile::tempdir().unwrap();
    let input = make_animated_gif(dir.path());
    let output = dir.path().join("out.png");

    let report = convert(&input, &output, &options_for(OutputFormat::Png), |_| {})
        .expect("an animation converts");

    assert_eq!(report.notes.len(), 1, "{:?}", report.notes);
    assert!(report.notes[0].contains("3 frames"), "{:?}", report.notes);
    assert_eq!(
        dominant_channel(&output),
        0,
        "the first frame is the red one"
    );

    let still = make_test_image(dir.path());
    let report = convert(
        &still,
        &dir.path().join("still.jpg"),
        &options_for(OutputFormat::Jpeg),
        |_| {},
    )
    .unwrap();
    assert!(report.notes.is_empty(), "{:?}", report.notes);
}

#[test]
fn a_frame_is_selected_by_index_and_only_by_index() {
    let dir = tempfile::tempdir().unwrap();
    let input = make_animated_gif(dir.path());

    for (index, channel) in [(0usize, 0usize), (1, 1), (2, 2)] {
        let output = dir.path().join(format!("frame{index}.png"));
        let report = convert(
            &input,
            &output,
            &ConvertOptions {
                to: OutputFormat::Png,
                sheet: Some(iqleb_core::SheetSelector::Index(index)),
                ..Default::default()
            },
            |_| {},
        )
        .unwrap_or_else(|e| panic!("frame {index}: {e}"));
        assert_eq!(dominant_channel(&output), channel, "frame {index}");
        assert!(report.notes.is_empty(), "frame {index}: {:?}", report.notes);
    }

    for given in ["abc", "-1", "99999999999999999999"] {
        let err = convert(
            &input,
            &dir.path().join("nope.png"),
            &ConvertOptions {
                to: OutputFormat::Png,
                sheet: Some(given.parse().unwrap()),
                ..Default::default()
            },
            |_| {},
        )
        .expect_err("a non-index value is not a frame selector");
        assert_eq!(err.kind(), "invalid-page-selector", "{given}");
        let message = err.to_string();
        assert!(message.starts_with(&format!("'{given}' is")), "{message}");
        assert!(
            message.contains("not a valid frame number (whole number from 0)"),
            "{message}"
        );
        assert!(message.contains("numbered from 0"), "{message}");
        assert!(message.contains("--page all"), "{message}");
        for wrong in ["isn't valid", "named", "sheet"] {
            assert!(!message.contains(wrong), "{message}");
        }
    }
}

#[test]
fn out_of_range_image_index_uses_zero_based_format_terminology() {
    let dir = tempfile::tempdir().unwrap();
    let png = make_test_image(dir.path());
    let gif = make_animated_gif(dir.path());
    let webp = dir.path().join("anim.webp");
    std::fs::write(&webp, animation_fixtures::animated_webp()).unwrap();
    let tiff = dir.path().join("scan.tif");
    std::fs::write(&tiff, tiff_fixtures::multipage_tiff()).unwrap();
    let output = dir.path().join("nope.png");
    std::fs::write(&output, b"keep existing output").unwrap();
    for (input, index, label, unit, has) in [
        (&png, 1, "Frame", "frame", "1 frame"),
        (&gif, 9, "Frame", "frame", "3 frames"),
        (&gif, usize::MAX, "Frame", "frame", "3 frames"),
        (&webp, 9, "Frame", "frame", "4 frames"),
        (&tiff, 9, "Page", "page", "3 pages"),
    ] {
        let err = convert(
            input,
            &output,
            &ConvertOptions {
                to: OutputFormat::Png,
                sheet: Some(iqleb_core::SheetSelector::Index(index)),
                ..Default::default()
            },
            |_| {},
        )
        .expect_err("an index past the last frame must fail");
        assert_eq!(
            err.to_string(),
            format!(
                "{label} index {index} is out of range — '{}' has {has}.",
                input.display()
            )
        );
        assert_eq!(err.kind(), "frame-index-out-of-range");
        assert!(err.fields().contains(&("unit", unit.to_owned())));
        assert!(err.fields().contains(&("index", index.to_string())));
        assert_eq!(std::fs::read(&output).unwrap(), b"keep existing output");
    }
}

#[test]
fn frames_mapped_in_one_pass_match_frames_converted_one_at_a_time() {
    let dir = tempfile::tempdir().unwrap();
    let mut items = vec![(make_test_image(dir.path()), 0)];
    for (name, bytes) in [
        ("disposal.gif", animation_fixtures::disposal_gif()),
        ("scan.tiff", tiff_fixtures::multipage_tiff()),
        ("variants.tiff", tiff_fixtures::variant_pages()),
        ("anim.webp", animation_fixtures::animated_webp()),
        (
            "broken.gif",
            animation_fixtures::gif_with_undecodable_third_frame(),
        ),
    ] {
        let input = dir.path().join(name);
        std::fs::write(&input, bytes).unwrap();
        items.extend((0..11).map(|frame| (input.clone(), frame)));
    }
    let convert_frame = |(input, frame): &(std::path::PathBuf, usize)| {
        let name = input.file_name().unwrap().to_string_lossy();
        let output = dir.path().join(format!("{name}-{frame}.png"));
        let options = ConvertOptions {
            to: OutputFormat::Png,
            sheet: Some(iqleb_core::SheetSelector::Index(*frame)),
            ..Default::default()
        };
        convert(input, &output, &options, |_| {})
            .map(|_| std::fs::read(&output).unwrap())
            .map_err(|error| error.to_string())
    };

    let alone: Vec<_> = items.iter().map(convert_frame).collect();
    assert_eq!(alone.iter().filter(|frame| frame.is_ok()).count(), 21);
    for (jobs, range) in [(1, 0..items.len()), (4, 0..items.len()), (4, 1..7)] {
        let together = iqleb_core::map_frames(
            &items[range.clone()],
            jobs,
            |(input, _)| Some(input.as_path()),
            convert_frame,
        );
        assert_eq!(together, alone[range], "jobs {jobs}");
    }
}

#[test]
fn animated_webp_png_output_honors_the_exif_orientation_everywhere() {
    let dir = tempfile::tempdir().unwrap();
    for (orientation, (width, height), order) in animation_fixtures::ORIENTED_WEBP_CASES {
        let input = dir.path().join(format!("oriented-{orientation}.webp"));
        std::fs::write(&input, animation_fixtures::oriented_webp(orientation)).unwrap();
        let expected: Vec<_> = animation_fixtures::ORIENTED_WEBP_FRAMES
            .iter()
            .map(|frame| {
                let pixels: Vec<u8> = order.iter().flat_map(|&at| frame[at]).collect();
                (width, height, pixels)
            })
            .collect();

        let image = inspect(&input, None).unwrap().image.unwrap();
        assert_eq!((image.width, image.height), (width, height));

        let convert_frame = |sheet: Option<iqleb_core::SheetSelector>, name: &str| {
            let output = dir.path().join(format!("{orientation}-{name}.png"));
            let options = ConvertOptions {
                to: OutputFormat::Png,
                sheet,
                ..Default::default()
            };
            convert(&input, &output, &options, |_| {}).unwrap();
            iqleb_image::decode_from_path(&output).unwrap().to_rgba8()
        };
        assert_eq!(convert_frame(None, "default"), expected[0]);
        let selected = |index| Some(iqleb_core::SheetSelector::Index(index));
        assert_eq!(convert_frame(selected(0), "selected-0"), expected[0]);
        assert_eq!(convert_frame(selected(1), "selected-1"), expected[1]);

        let items = [(input.clone(), 0usize), (input.clone(), 1)];
        let fanned = iqleb_core::map_frames(
            &items,
            1,
            |(input, _)| Some(input.as_path()),
            |(_, index)| convert_frame(selected(*index), &format!("fanout-{index}")),
        );
        assert_eq!(fanned, expected, "orientation {orientation} fanout");
    }
}
