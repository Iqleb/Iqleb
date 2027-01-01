use iqleb_core::{
    check_fanout_bytes, check_fanout_layouts, planned_fanout_bytes, FanoutBytesRefusal,
    FrameLayout, OutputFormat, MAX_FANOUT_OUTPUT_BYTES,
};
use std::path::{Path, PathBuf};

const TARGETS: [OutputFormat; 7] = [
    OutputFormat::Bmp,
    OutputFormat::Png,
    OutputFormat::Tiff,
    OutputFormat::Webp,
    OutputFormat::Jpeg,
    OutputFormat::Gif,
    OutputFormat::Pdf,
];

fn layout(width: u32, height: u32, channels: u8, sample_bytes: u8) -> FrameLayout {
    FrameLayout {
        width,
        height,
        channels,
        sample_bytes,
        frames: 1,
    }
}

fn animation(frames: u64) -> Vec<FrameLayout> {
    vec![FrameLayout {
        frames,
        ..layout(7, 5, 4, 1)
    }]
}

fn mixed_pages() -> Vec<FrameLayout> {
    vec![
        layout(3, 2, 1, 1),
        layout(5, 4, 3, 2),
        layout(9, 1, 4, 1),
        layout(2, 2, 2, 2),
    ]
}

#[test]
fn bmp_rows_are_padded_to_four_bytes_and_carry_a_header() {
    let widths_and_row_bytes = [(1u32, 4u64), (2, 8), (3, 12), (4, 16), (5, 20)];
    for (width, row) in widths_and_row_bytes {
        let planned = planned_fanout_bytes(&[layout(width, 3, 4, 1)], OutputFormat::Bmp);
        assert_eq!(planned, 122 + row * 3, "width {width}");
    }
    let rgb = planned_fanout_bytes(&[layout(3, 2, 3, 1)], OutputFormat::Bmp);
    assert_eq!(rgb, 54 + 12 * 2);
    let rgb_odd = planned_fanout_bytes(&[layout(5, 2, 3, 1)], OutputFormat::Bmp);
    assert_eq!(rgb_odd, 54 + 16 * 2);
}

#[test]
fn bmp_grey_frames_carry_a_palette() {
    let planned = planned_fanout_bytes(&[layout(3, 2, 1, 1)], OutputFormat::Bmp);
    assert_eq!(planned, 54 + 1024 + 4 * 2);
}

#[test]
fn bmp_writes_eight_bit_samples_whatever_the_stored_depth() {
    let wide = planned_fanout_bytes(&[layout(4, 2, 3, 2)], OutputFormat::Bmp);
    let narrow = planned_fanout_bytes(&[layout(4, 2, 3, 1)], OutputFormat::Bmp);
    assert_eq!(wide, narrow);
}

#[test]
fn bmp_expands_grey_alpha_to_four_channels() {
    let planned = planned_fanout_bytes(&[layout(5, 2, 2, 1)], OutputFormat::Bmp);
    assert_eq!(planned, 122 + 20 * 2);
}

#[test]
fn other_targets_plan_the_stored_pixel_bytes() {
    for target in [
        OutputFormat::Png,
        OutputFormat::Tiff,
        OutputFormat::Webp,
        OutputFormat::Jpeg,
        OutputFormat::Gif,
        OutputFormat::Pdf,
    ] {
        assert_eq!(planned_fanout_bytes(&animation(3), target), 7 * 5 * 4 * 3);
        assert_eq!(
            planned_fanout_bytes(&mixed_pages(), target),
            6 + 5 * 4 * 3 * 2 + 9 * 4 + 2 * 2 * 2 * 2
        );
    }
}

#[test]
fn planned_bytes_sum_over_every_frame() {
    for target in TARGETS {
        let one = planned_fanout_bytes(&animation(1), target);
        assert_eq!(planned_fanout_bytes(&animation(12), target), one * 12);
        assert_eq!(planned_fanout_bytes(&[], target), 0);
    }
}

#[test]
fn a_total_equal_to_the_ceiling_is_accepted_for_every_target() {
    for target in TARGETS {
        for layouts in [animation(9), mixed_pages()] {
            let total = planned_fanout_bytes(&layouts, target);
            assert_eq!(check_fanout_layouts(&layouts, target, total), Ok(()));
        }
    }
}

#[test]
fn a_total_one_byte_over_the_ceiling_is_refused_for_every_target() {
    for target in TARGETS {
        for layouts in [animation(9), mixed_pages()] {
            let total = planned_fanout_bytes(&layouts, target);
            assert_eq!(
                check_fanout_layouts(&layouts, target, total - 1),
                Err(FanoutBytesRefusal {
                    bytes: total,
                    ceiling: total - 1
                })
            );
        }
    }
}

#[test]
fn a_frame_count_over_the_boundary_flips_the_decision() {
    for target in TARGETS {
        let ceiling = planned_fanout_bytes(&animation(8), target);
        assert!(check_fanout_layouts(&animation(8), target, ceiling).is_ok());
        assert!(check_fanout_layouts(&animation(9), target, ceiling).is_err());
    }
}

#[test]
fn a_frame_too_large_to_count_is_refused_at_any_ceiling() {
    let huge = [layout(u32::MAX, u32::MAX, 4, 8)];
    for target in TARGETS {
        assert_eq!(planned_fanout_bytes(&huge, target), u64::MAX);
        assert!(check_fanout_layouts(&huge, target, MAX_FANOUT_OUTPUT_BYTES).is_err());
    }
}

#[test]
fn a_sum_that_overflows_is_refused() {
    let large = layout(u32::MAX, 2_147_483_647, 1, 1);
    for frames in [1usize, 2, 3] {
        let planned = planned_fanout_bytes(&vec![large; frames], OutputFormat::Png);
        let expected = if frames == 3 {
            u64::MAX
        } else {
            u64::from(u32::MAX) * 2_147_483_647 * frames as u64
        };
        assert_eq!(planned, expected, "{frames} frames");
        assert!(check_fanout_layouts(
            &vec![large; frames],
            OutputFormat::Png,
            MAX_FANOUT_OUTPUT_BYTES
        )
        .is_err());
    }
}

#[test]
fn a_frame_count_that_overflows_the_product_is_refused() {
    let many = FrameLayout {
        frames: u64::MAX,
        ..layout(2, 1, 1, 1)
    };
    assert_eq!(planned_fanout_bytes(&[many], OutputFormat::Png), u64::MAX);
    assert!(check_fanout_layouts(&[many], OutputFormat::Png, MAX_FANOUT_OUTPUT_BYTES).is_err());
    let exact = FrameLayout {
        frames: MAX_FANOUT_OUTPUT_BYTES,
        ..layout(1, 1, 1, 1)
    };
    assert!(check_fanout_layouts(&[exact], OutputFormat::Png, MAX_FANOUT_OUTPUT_BYTES).is_ok());
}

#[test]
fn the_documented_ceiling_is_thirty_two_gibibytes() {
    assert_eq!(MAX_FANOUT_OUTPUT_BYTES, 32 * 1024 * 1024 * 1024);
}

fn gif(dir: &Path, frames: usize) -> PathBuf {
    use image::codecs::gif::GifEncoder;
    use image::{Frame, RgbaImage};

    let path = dir.join("a.gif");
    let mut encoder = GifEncoder::new(std::fs::File::create(&path).unwrap());
    for index in 0..frames {
        let pixel = image::Rgba([index as u8 * 40, 30, 30, 255]);
        encoder
            .encode_frame(Frame::new(RgbaImage::from_pixel(7, 5, pixel)))
            .unwrap();
    }
    drop(encoder);
    path
}

struct Page {
    width: u32,
    height: u32,
    bits: u16,
    samples: u16,
    photometric: u16,
    extra: bool,
}

fn page(width: u32, height: u32, bits: u16, samples: u16, photometric: u16) -> Page {
    Page {
        width,
        height,
        bits,
        samples,
        photometric,
        extra: matches!((samples, photometric), (2, 1) | (4, 2)),
    }
}

fn tiff(pages: &[Page]) -> Vec<u8> {
    let mut bytes = b"II*\0\x08\0\0\0".to_vec();
    for (index, page) in pages.iter().enumerate() {
        let data = (page.width * page.height * u32::from(page.bits / 8) * u32::from(page.samples))
            as usize;
        let palette = page.photometric == 3;
        let mut entries: Vec<(u16, u16, u32, u32)> = vec![
            (256, 4, 1, page.width),
            (257, 4, 1, page.height),
            (258, 3, u32::from(page.samples), u32::from(page.bits)),
            (262, 3, 1, u32::from(page.photometric)),
            (273, 4, 1, 0),
            (277, 3, 1, u32::from(page.samples)),
            (278, 4, 1, page.height),
            (279, 4, 1, data as u32),
        ];
        if page.extra {
            entries.push((338, 3, 1, 2));
        }
        if palette {
            entries.push((320, 3, 768, 0));
        }
        entries.sort_by_key(|entry| entry.0);
        let ifd = bytes.len() as u32;
        let table = 2 + 12 * entries.len() as u32 + 4;
        let mut out_of_line: Vec<u8> = Vec::new();
        let base = ifd + table;
        for entry in &mut entries {
            if entry.0 == 258 && page.samples > 1 {
                let at = base + out_of_line.len() as u32;
                for _ in 0..page.samples {
                    out_of_line.extend(page.bits.to_le_bytes());
                }
                entry.3 = at;
            }
            if entry.0 == 320 {
                entry.3 = base + out_of_line.len() as u32;
                out_of_line.extend(std::iter::repeat_n(0u8, 768 * 2));
            }
        }
        let pixels = base + out_of_line.len() as u32;
        bytes.extend((entries.len() as u16).to_le_bytes());
        for (tag, kind, count, value) in entries {
            let value = if tag == 273 { pixels } else { value };
            bytes.extend(tag.to_le_bytes());
            bytes.extend(kind.to_le_bytes());
            bytes.extend(count.to_le_bytes());
            bytes.extend(value.to_le_bytes());
        }
        let next = if index + 1 == pages.len() {
            0
        } else {
            pixels + data as u32
        };
        bytes.extend(next.to_le_bytes());
        bytes.extend(out_of_line);
        bytes.extend(std::iter::repeat_n(7u8, data));
    }
    bytes
}

#[test]
fn an_animation_read_from_a_file_plans_a_canvas_sized_rgba_frame_each() {
    let dir = tempfile::tempdir().unwrap();
    let input = gif(dir.path(), 3);
    let layouts = iqleb_image::frame_layouts(&input).unwrap();
    assert_eq!(layouts, animation(3));
}

#[test]
fn tiff_pages_plan_their_own_sizes_and_depths() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("scan.tiff");
    let pages = [
        page(4, 3, 8, 1, 1),
        page(6, 2, 16, 1, 1),
        page(4, 4, 8, 1, 3),
        page(5, 5, 8, 3, 2),
        page(3, 3, 16, 3, 2),
        page(2, 4, 8, 4, 2),
        page(2, 2, 16, 4, 2),
        page(8, 2, 1, 1, 1),
        page(4, 4, 8, 5, 2),
    ];
    std::fs::write(&input, tiff(&pages)).unwrap();
    let layouts = iqleb_image::frame_layouts(&input).unwrap();
    assert_eq!(
        layouts,
        vec![
            layout(4, 3, 1, 1),
            layout(6, 2, 1, 2),
            layout(4, 4, 3, 2),
            layout(5, 5, 3, 1),
            layout(3, 3, 3, 2),
            layout(2, 4, 4, 1),
            layout(2, 2, 4, 2),
            layout(8, 2, 1, 1),
            layout(4, 4, 4, 4),
        ]
    );
}

#[test]
fn the_file_check_accepts_a_total_below_the_default_ceiling() {
    let dir = tempfile::tempdir().unwrap();
    let input = gif(dir.path(), 3);
    for target in TARGETS {
        assert_eq!(
            check_fanout_bytes(&input, target).unwrap(),
            Ok(()),
            "{target:?}"
        );
    }
}

#[test]
fn the_file_check_reports_an_unreadable_input_as_its_own_error() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("a.gif");
    std::fs::write(&input, b"GIF89a").unwrap();
    assert!(check_fanout_bytes(&input, OutputFormat::Png).is_err());
}

#[test]
fn the_bmp_plan_equals_the_written_size_for_tiff_layouts_and_rgba_frames() {
    use iqleb_core::{convert, ConvertOptions};

    let dir = tempfile::tempdir().unwrap();
    let cases = [
        page(5, 3, 8, 1, 1),
        page(5, 3, 16, 1, 1),
        page(5, 3, 8, 3, 2),
        page(5, 3, 16, 3, 2),
        page(5, 3, 8, 4, 2),
        page(5, 3, 16, 4, 2),
        page(5, 3, 8, 1, 3),
        page(7, 2, 8, 3, 2),
        page(1, 1, 8, 4, 2),
    ];
    for (index, case) in cases.into_iter().enumerate() {
        let input = dir.path().join(format!("p{index}.tiff"));
        std::fs::write(&input, tiff(&[case])).unwrap();
        let output = dir.path().join(format!("p{index}.bmp"));
        let options = ConvertOptions {
            to: OutputFormat::Bmp,
            ..Default::default()
        };
        convert(&input, &output, &options, |_| {}).unwrap();
        let layouts = iqleb_image::frame_layouts(&input).unwrap();
        let written = std::fs::metadata(&output).unwrap().len();
        assert_eq!(
            planned_fanout_bytes(&layouts, OutputFormat::Bmp),
            written,
            "case {index}"
        );
    }
    let animated = gif(dir.path(), 1);
    let output = dir.path().join("a.bmp");
    let options = ConvertOptions {
        to: OutputFormat::Bmp,
        ..Default::default()
    };
    convert(&animated, &output, &options, |_| {}).unwrap();
    let layouts = iqleb_image::frame_layouts(&animated).unwrap();
    assert_eq!(
        planned_fanout_bytes(&layouts, OutputFormat::Bmp),
        std::fs::metadata(&output).unwrap().len()
    );
}

#[test]
fn the_refusal_sentence_names_the_count_the_planned_size_and_the_single_part_flag() {
    let refusal = FanoutBytesRefusal {
        bytes: 40 * 1024 * 1024 * 1024,
        ceiling: MAX_FANOUT_OUTPUT_BYTES,
    };
    let name = Path::new("name.gif");
    assert_eq!(
        iqleb_core::fanout_bytes_message(name, 40, iqleb_core::FanoutPart::Frame, &refusal),
        "'name.gif' has 40 frames that would write about 40.0 GiB — more than the 32.0 GiB one run writes. Convert one frame at a time (--page N instead of --page all on the command line)."
    );
    assert!(
        iqleb_core::fanout_bytes_message(name, 1, iqleb_core::FanoutPart::Page, &refusal)
            .contains("has 1 page that")
    );
    assert!(iqleb_core::fanout_bytes_message(
        name,
        12_345,
        iqleb_core::FanoutPart::Frame,
        &refusal
    )
    .contains("has 12,345 frames"));
}
