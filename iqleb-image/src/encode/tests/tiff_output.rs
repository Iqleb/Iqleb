use super::*;

#[test]
fn tiff_rgba_output_declares_unassociated_alpha() {
    use tiff::decoder::Decoder;
    use tiff::tags::Tag;

    let rgba8 = image::DynamicImage::ImageRgba8(
        image::RgbaImage::from_raw(2, 1, vec![200, 100, 50, 128, 1, 2, 3, 255]).unwrap(),
    );
    let rgba16 = image::DynamicImage::ImageRgba16(
        image::ImageBuffer::from_raw(2, 1, vec![60000, 100, 50, 128, 1, 2, 3, 65535]).unwrap(),
    );
    let rgba32f = image::DynamicImage::ImageRgba32F(
        image::ImageBuffer::from_raw(2, 1, vec![0.5, 0.25, 0.125, 0.5, 1., 1., 1., 1.]).unwrap(),
    );
    for source in [rgba8, rgba16, rgba32f] {
        let color = source.color();
        let bytes = encode_to_memory(
            EncodeFormat::Tiff,
            &DecodedImage::from_dynamic(source.clone()),
            ImageOptions::default(),
        )
        .unwrap();
        let mut decoder = Decoder::new(Cursor::new(&bytes)).unwrap();
        assert_eq!(
            decoder
                .find_tag_unsigned_vec::<u16>(Tag::ExtraSamples)
                .unwrap(),
            Some(vec![2]),
            "{color:?}"
        );
        assert_eq!(
            decoder
                .find_tag_unsigned::<u16>(Tag::SamplesPerPixel)
                .unwrap(),
            Some(4),
            "{color:?}"
        );
        let decoded = decode_from_memory(&bytes).unwrap();
        assert_eq!(decoded.inner(), &source, "{color:?}");
    }
}

#[test]
fn tiff_output_has_no_predictor_tag() {
    use tiff::decoder::Decoder;
    use tiff::tags::Tag;

    let sources = [
        image::DynamicImage::ImageLuma8(image::GrayImage::from_raw(2, 1, vec![1, 2]).unwrap()),
        image::DynamicImage::ImageLuma16(
            image::ImageBuffer::from_raw(2, 1, vec![1, 60000]).unwrap(),
        ),
        image::DynamicImage::ImageRgb8(
            image::RgbImage::from_raw(2, 1, vec![1, 2, 3, 4, 5, 6]).unwrap(),
        ),
        image::DynamicImage::ImageRgb16(
            image::ImageBuffer::from_raw(2, 1, vec![1, 2, 3, 4, 5, 60000]).unwrap(),
        ),
        image::DynamicImage::ImageRgba8(
            image::RgbaImage::from_raw(2, 1, vec![1, 2, 3, 4, 5, 6, 7, 8]).unwrap(),
        ),
        image::DynamicImage::ImageRgba16(
            image::ImageBuffer::from_raw(2, 1, vec![1, 2, 3, 4, 5, 6, 7, 60000]).unwrap(),
        ),
        image::DynamicImage::ImageRgb32F(
            image::ImageBuffer::from_raw(2, 1, vec![0.5, 0.25, 0.125, 1., 1., 0.]).unwrap(),
        ),
        image::DynamicImage::ImageLumaA8(
            image::ImageBuffer::from_raw(2, 1, vec![1, 2, 3, 4]).unwrap(),
        ),
    ];
    for source in sources {
        let color = source.color();
        let bytes = encode_to_memory(
            EncodeFormat::Tiff,
            &DecodedImage::from_dynamic(source.clone()),
            ImageOptions::default(),
        )
        .unwrap();
        let mut decoder = Decoder::new(Cursor::new(&bytes)).unwrap();
        assert_eq!(
            decoder.find_tag_unsigned::<u16>(Tag::Compression).unwrap(),
            Some(1),
            "{color:?}"
        );
        assert!(
            decoder.find_tag(Tag::Predictor).unwrap().is_none(),
            "{color:?}"
        );
        if color != image::ColorType::La8 {
            assert_eq!(
                decode_from_memory(&bytes).unwrap().inner(),
                &source,
                "{color:?}"
            );
        }
    }
}
