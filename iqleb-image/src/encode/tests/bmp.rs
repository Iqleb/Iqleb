use super::*;

#[test]
fn grey_alpha_becomes_rgba_for_bmp_with_alpha_kept() {
    let la8 = image::DynamicImage::ImageLumaA8(
        image::GrayAlphaImage::from_raw(2, 1, vec![0, 0, 200, 255]).unwrap(),
    );
    let la16 = image::DynamicImage::ImageLumaA16(
        image::ImageBuffer::from_raw(2, 1, vec![0u16, 0, 50000, 65535]).unwrap(),
    );
    for source in [la8, la16] {
        let color = source.color();
        let bytes = encode_to_memory(
            EncodeFormat::Bmp,
            &DecodedImage::from_dynamic(source),
            ImageOptions::default(),
        )
        .unwrap();
        let decoded = decode_from_memory(&bytes).unwrap();
        assert_eq!(
            decoded.inner().color(),
            image::ColorType::Rgba8,
            "{color:?}"
        );
        let (_, _, rgba) = decoded.to_rgba8();
        assert_eq!(rgba[3], 0, "{color:?}");
        assert_eq!(rgba[7], 255, "{color:?}");
    }
}
