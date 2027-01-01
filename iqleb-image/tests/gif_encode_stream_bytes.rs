use image::{DynamicImage, ImageBuffer};
use iqleb_image::{encode_to_memory, DecodedImage, EncodeFormat, ImageOptions};

#[path = "support/gif_family.rs"]
mod gif_family;

#[test]
fn a_seeded_family_of_images_writes_the_bytes_the_buffered_encoder_wrote() {
    let all: Vec<u8> = gif_family::family()
        .into_iter()
        .flat_map(|image| {
            let bytes = encode_to_memory(
                EncodeFormat::Gif,
                &DecodedImage::from_dynamic(image),
                ImageOptions::default(),
            )
            .unwrap();
            let (length, hash) = gif_family::fingerprint(&bytes);
            [length.to_le_bytes(), hash.to_le_bytes()].concat()
        })
        .collect();
    assert_eq!(gif_family::fingerprint(&all), gif_family::EXPECTED);
}

#[test]
fn an_image_and_its_gif_round_trip_through_a_path_and_memory_alike() {
    let image = DecodedImage::from_dynamic(DynamicImage::ImageRgb8(ImageBuffer::from_fn(
        50,
        40,
        |x, y| image::Rgb([(x * 5) as u8, (y * 6) as u8, (x ^ y) as u8]),
    )));
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("out.gif");
    iqleb_image::encode_to_path(&path, &image, ImageOptions::default()).unwrap();
    let memory = encode_to_memory(EncodeFormat::Gif, &image, ImageOptions::default()).unwrap();
    assert_eq!(std::fs::read(path).unwrap(), memory);
}
