use image::{DynamicImage, ImageBuffer, Rgb, Rgba};
use iqleb_image::{decode_from_memory, encode_to_memory, DecodedImage, EncodeFormat, ImageOptions};

const SIDE: u32 = 500;

fn gradient() -> ImageBuffer<Rgb<u8>, Vec<u8>> {
    ImageBuffer::from_fn(SIDE, SIDE, |x, y| {
        let along = |i: u32| (i * 255 / (SIDE - 1)) as u8;
        Rgb([along(x), along(y), 255 - along(x)])
    })
}

fn round_trip(image: DynamicImage) -> Vec<u8> {
    let bytes = encode_to_memory(
        EncodeFormat::Gif,
        &DecodedImage::from_dynamic(image),
        ImageOptions::default(),
    )
    .unwrap();
    decode_from_memory(&bytes).unwrap().to_rgba8().2
}

fn errors(decoded: &[u8], source: &[u8], channels: usize) -> (f64, u8) {
    let differences: Vec<u8> = decoded
        .as_chunks::<4>()
        .0
        .iter()
        .zip(source.chunks_exact(channels))
        .flat_map(|(d, s)| (0..3).map(move |c| d[c].abs_diff(s[c])))
        .collect();
    let mean = differences.iter().map(|&d| f64::from(d)).sum::<f64>() / differences.len() as f64;
    (mean, *differences.iter().max().unwrap())
}

#[test]
fn a_two_axis_gradient_keeps_its_mean_error_near_the_best_quantisers() {
    let source = gradient();
    let decoded = round_trip(DynamicImage::ImageRgb8(source.clone()));
    let (mean, max) = errors(&decoded, source.as_raw(), 3);
    assert!(mean < 6.0, "mean error {mean}");
    assert!(max < 40, "max error {max}");
}

#[test]
fn a_two_axis_gradient_with_transparent_pixels_stays_close_and_keeps_its_holes() {
    let opaque = gradient();
    let source = ImageBuffer::from_fn(SIDE, SIDE, |x, y| {
        let Rgb([r, g, b]) = *opaque.get_pixel(x, y);
        Rgba([r, g, b, if (x + y) % 7 == 0 { 0 } else { 255 }])
    });
    let decoded = round_trip(DynamicImage::ImageRgba8(source.clone()));
    for (decoded, source) in decoded.as_chunks::<4>().0.iter().zip(source.pixels()) {
        assert_eq!(decoded[3], source.0[3]);
    }
    let kept: Vec<usize> = source
        .pixels()
        .enumerate()
        .filter(|(_, p)| p.0[3] != 0)
        .map(|(i, _)| i)
        .collect();
    let decoded_kept: Vec<u8> = kept
        .iter()
        .flat_map(|&i| decoded[i * 4..][..4].to_vec())
        .collect();
    let source_kept: Vec<u8> = kept
        .iter()
        .flat_map(|&i| source.as_raw()[i * 4..][..4].to_vec())
        .collect();
    let (mean, max) = errors(&decoded_kept, &source_kept, 4);
    assert!(mean < 6.0, "mean error {mean}");
    assert!(max < 40, "max error {max}");
}

#[test]
fn colours_that_fit_one_per_bucket_are_kept_within_one_bucket() {
    let source = ImageBuffer::from_fn(40, 40, |x, y| {
        let index = y * 40 + x;
        Rgb([
            (index % 12) as u8,
            (index / 12 % 12) as u8,
            (index / 144) as u8 * 3,
        ])
    });
    let decoded = round_trip(DynamicImage::ImageRgb8(source.clone()));
    let (_, max) = errors(&decoded, source.as_raw(), 3);
    assert!(max < 8, "max error {max}");
}

#[test]
fn the_same_gradient_encodes_to_the_same_bytes_twice() {
    let image = DecodedImage::from_dynamic(DynamicImage::ImageRgb8(gradient()));
    let encode = || encode_to_memory(EncodeFormat::Gif, &image, ImageOptions::default()).unwrap();
    assert_eq!(encode(), encode());
}

fn ramp(colours: u32, holes: bool) -> ImageBuffer<Rgba<u8>, Vec<u8>> {
    ImageBuffer::from_fn(32, 32, |x, y| {
        let index = (y * 32 + x) % (colours + u32::from(holes));
        if index == colours {
            Rgba([9, 9, 9, 0])
        } else {
            Rgba([index as u8, (index / 256) as u8, 40, 255])
        }
    })
}

fn is_exact(colours: u32, holes: bool) -> bool {
    let source = ramp(colours, holes);
    let decoded = round_trip(DynamicImage::ImageRgba8(source.clone()));
    decoded
        .as_chunks::<4>()
        .0
        .iter()
        .zip(source.pixels())
        .all(|(d, s)| d[3] == s.0[3] && (s.0[3] == 0 || d[..3] == s.0[..3]))
}

#[test]
fn a_palette_that_fits_is_written_exactly_and_one_colour_more_is_quantised() {
    assert!(is_exact(256, false));
    assert!(!is_exact(257, false));
    assert!(is_exact(255, true));
    assert!(!is_exact(256, true));
}

fn grid_colour(bucket: u32) -> [u8; 3] {
    [(bucket % 32 * 8) as u8, (bucket / 32 * 8) as u8, 0]
}

#[test]
fn transparent_pixels_take_no_entry_and_entries_are_rounded_means() {
    let mut pixels: Vec<Rgba<u8>> = (0..255)
        .flat_map(|bucket| {
            let [r, g, _] = grid_colour(bucket);
            [0, 1, 1].map(|b| Rgba([r, g, b, 255]))
        })
        .collect();
    pixels.extend([Rgba([255, 255, 255, 0]); 400]);
    let width = pixels.len() as u32;
    let source = ImageBuffer::from_fn(width, 1, |x, _| pixels[x as usize]);
    let decoded = round_trip(DynamicImage::ImageRgba8(source.clone()));
    let kept: Vec<usize> = (0..765).collect();
    let pick = |bytes: &[u8]| -> Vec<u8> {
        kept.iter()
            .flat_map(|&i| bytes[i * 4..][..4].to_vec())
            .collect()
    };
    let (mean, max) = errors(&pick(&decoded), &pick(source.as_raw()), 4);
    assert!(max <= 1, "max error {max}");
    assert!(mean < 0.15, "mean error {mean}");
}

#[test]
fn a_bucket_holding_most_pixels_does_not_cost_a_palette_entry() {
    let mut pixels: Vec<Rgb<u8>> = (0..257).map(|bucket| Rgb(grid_colour(bucket))).collect();
    pixels.extend([Rgb(grid_colour(0)); 3000]);
    let width = pixels.len() as u32;
    let source = ImageBuffer::from_fn(width, 1, |x, _| pixels[x as usize]);
    let decoded = round_trip(DynamicImage::ImageRgb8(source));
    let distinct: std::collections::HashSet<[u8; 4]> =
        decoded.as_chunks::<4>().0.iter().copied().collect();
    assert_eq!(distinct.len(), 256);
}

fn distinct_colours(decoded: &[u8]) -> usize {
    decoded
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|pixel| pixel[3] != 0)
        .map(|pixel| [pixel[0], pixel[1], pixel[2]])
        .collect::<std::collections::HashSet<_>>()
        .len()
}

#[test]
fn a_grey_ramp_with_a_hole_keeps_every_entry_the_palette_can_hold() {
    let source = ImageBuffer::from_fn(256, 2, |x, y| {
        let grey = x as u8;
        Rgba([grey, grey, grey, if x == 0 && y == 1 { 0 } else { 255 }])
    });
    let decoded = round_trip(DynamicImage::ImageRgba8(source));
    assert_eq!(distinct_colours(&decoded), 255);
}

#[test]
fn colours_in_few_buckets_still_fill_the_palette() {
    let source = ImageBuffer::from_fn(300, 1, |x, _| {
        Rgb([100 + (x % 30) as u8, 40 + (x / 30) as u8, 7])
    });
    let decoded = round_trip(DynamicImage::ImageRgb8(source));
    assert!(distinct_colours(&decoded) > 200);
}

#[test]
fn many_black_pixels_do_not_make_a_small_palette_look_oversized() {
    let source = ImageBuffer::from_fn(40, 20, |x, _| match x {
        0 => Rgb([1, 1, 1]),
        1 => Rgb([2, 2, 2]),
        _ => Rgb([0, 0, 0]),
    });
    let decoded = round_trip(DynamicImage::ImageRgb8(source.clone()));
    for (decoded, source) in decoded.as_chunks::<4>().0.iter().zip(source.pixels()) {
        assert_eq!(decoded[..3], source.0);
    }
}

fn cells_with_colours_inside_each_bucket(cells: u32) -> ImageBuffer<Rgb<u8>, Vec<u8>> {
    let pixels: Vec<Rgb<u8>> = (0..cells)
        .flat_map(|cell| {
            let [r, g, _] = grid_colour(cell);
            (0..8u8).flat_map(move |b| {
                vec![Rgb([r, g, b]); 1 + (cell * 7 + u32::from(b) * 3) as usize % 13]
            })
        })
        .collect();
    ImageBuffer::from_fn(pixels.len() as u32, 1, |x, _| pixels[x as usize])
}

#[test]
fn colours_in_fewer_buckets_than_entries_are_written_within_one_bucket() {
    let source = cells_with_colours_inside_each_bucket(100);
    let decoded = round_trip(DynamicImage::ImageRgb8(source.clone()));
    let (_, max) = errors(&decoded, source.as_raw(), 3);
    assert!(max <= 7, "max error {max}");
}

#[test]
fn colours_in_few_buckets_encode_to_the_same_bytes_every_time_in_one_process() {
    let pixels: Vec<Rgb<u8>> = (0..100)
        .flat_map(|cell| {
            let [r, g, _] = grid_colour(cell);
            (0..8u8).flat_map(move |colour| {
                let copies = 1 + (cell * 5 + u32::from(colour) * 3) as usize % 7;
                vec![Rgb([r, g + colour % 2, colour / 2]); copies]
            })
        })
        .collect();
    let source = DynamicImage::ImageRgb8(ImageBuffer::from_fn(pixels.len() as u32, 1, |x, _| {
        pixels[x as usize]
    }));
    let encodings: std::collections::HashSet<Vec<u8>> = (0..20)
        .map(|_| {
            encode_to_memory(
                EncodeFormat::Gif,
                &DecodedImage::from_dynamic(source.clone()),
                ImageOptions::default(),
            )
            .unwrap()
        })
        .collect();
    assert_eq!(encodings.len(), 1);
}
