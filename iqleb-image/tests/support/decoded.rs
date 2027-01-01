use iqleb_image::DecodedImage;

pub fn rgb(image: &DecodedImage) -> Vec<u8> {
    image
        .to_rgba8()
        .2
        .chunks(4)
        .flat_map(|pixel| pixel[..3].to_vec())
        .collect()
}
