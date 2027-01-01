use image::{DynamicImage, ImageBuffer};
use iqleb_image::{decode_from_path, encode_to_memory, DecodedImage, EncodeFormat, ImageOptions};

const HEADER_BYTES: usize = 18;
const FOOTER_BYTES: usize = 26;

fn pictures(width: u32, height: u32, value: impl Fn(u32) -> u8 + Copy) -> [DynamicImage; 3] {
    let samples = |channels: u32| -> Vec<u8> {
        (0..width * height)
            .flat_map(|pixel| {
                (0..channels).map(move |channel| value(pixel).wrapping_add(channel as u8))
            })
            .collect()
    };
    [
        DynamicImage::ImageLuma8(ImageBuffer::from_raw(width, height, samples(1)).unwrap()),
        DynamicImage::ImageRgb8(ImageBuffer::from_raw(width, height, samples(3)).unwrap()),
        DynamicImage::ImageRgba8(ImageBuffer::from_raw(width, height, samples(4)).unwrap()),
    ]
}

fn assert_every_row_ends_a_packet(tga: &[u8], picture: &DynamicImage) {
    let width = picture.width() as usize;
    let pixel_bytes = usize::from(picture.color().bytes_per_pixel());
    let mut packets = &tga[HEADER_BYTES..tga.len() - FOOTER_BYTES];
    let mut pixels = 0;
    while let Some((head, rest)) = packets.split_first() {
        let count = usize::from(head & 0x7f) + 1;
        assert!(
            pixels % width + count <= width,
            "a packet of {count} pixels starts at {} of {width}",
            pixels % width
        );
        pixels += count;
        packets = &rest[if head & 0x80 == 0 { count } else { 1 } * pixel_bytes..];
    }
    assert_eq!(pixels, width * picture.height() as usize);
}

#[test]
fn no_run_length_packet_crosses_the_end_of_a_row() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("picture.tga");
    for width in [1, 2, 64, 127, 128, 129, 300] {
        let plain = pictures(width, 3, |_| 200);
        let stepped = pictures(width, 3, |pixel| (pixel / 5 * 40) as u8);
        let changing = pictures(width, 3, |pixel| (pixel * 7) as u8);
        for picture in plain.into_iter().chain(stepped).chain(changing) {
            let source = DecodedImage::from_dynamic(picture.clone());
            let tga =
                encode_to_memory(EncodeFormat::Tga, &source, ImageOptions::default()).unwrap();
            assert_every_row_ends_a_packet(&tga, &picture);
            std::fs::write(&path, &tga).unwrap();
            let back = decode_from_path(&path).unwrap();
            assert_eq!(back.color_type(), source.color_type());
            assert_eq!(back.to_rgba8(), source.to_rgba8(), "{width}");
        }
    }
}

#[test]
fn a_picture_that_tga_cannot_describe_is_refused() {
    for (width, height) in [(1, 65_536), (65_536, 1), (0, 1), (1, 0)] {
        let source = DecodedImage::from_dynamic(DynamicImage::new_luma8(width, height));
        assert!(
            encode_to_memory(EncodeFormat::Tga, &source, ImageOptions::default()).is_err(),
            "{width}x{height}"
        );
    }
}
