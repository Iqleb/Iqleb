use std::fs;
use std::path::PathBuf;

use iqleb_image::{
    decode_from_memory, decode_from_path, read_header_from_path, DecodedImage, ImageError,
};

struct Pin {
    name: String,
    sha256: String,
    size: u64,
    expect: String,
    orientation: u8,
    offset: usize,
    length: usize,
    width: u32,
    height: u32,
}

fn pins() -> Vec<Pin> {
    include_str!("support/raw_corpus.tsv")
        .lines()
        .filter(|line| !line.starts_with('#') && !line.is_empty())
        .map(|line| {
            let f: Vec<&str> = line.split('\t').collect();
            Pin {
                name: f[0].to_string(),
                sha256: f[1].to_string(),
                size: f[2].parse().unwrap(),
                expect: f[3].to_string(),
                orientation: f[4].parse().unwrap(),
                offset: f[5].parse().unwrap(),
                length: f[6].parse().unwrap(),
                width: f[7].parse().unwrap(),
                height: f[8].parse().unwrap(),
            }
        })
        .collect()
}

fn corpus_file(pin: &Pin) -> PathBuf {
    let dir = std::env::var("IQLEB_RAW_CORPUS")
        .expect("IQLEB_RAW_CORPUS must name the folder that holds the pinned raw.pixls.us files");
    let extension = pin.name.rsplit('.').next().unwrap().to_ascii_lowercase();
    let path = PathBuf::from(dir).join(format!("{}.{extension}", pin.sha256));
    assert_eq!(fs::metadata(&path).unwrap().len(), pin.size, "{}", pin.name);
    path
}

fn expected(pin: &Pin, preview: &[u8]) -> (u32, u32, Vec<u8>) {
    let (width, height, pixels) = decode_from_memory(preview).unwrap().to_rgba8();
    if (width, height) != (pin.width, pin.height) {
        return (width, height, pixels);
    }
    let mut image =
        image::DynamicImage::ImageRgba8(image::RgbaImage::from_raw(width, height, pixels).unwrap());
    image.apply_orientation(image::metadata::Orientation::from_exif(pin.orientation).unwrap());
    let rgba = image.to_rgba8();
    (rgba.width(), rgba.height(), rgba.into_raw())
}

fn refusal_text(error: ImageError) -> String {
    match error {
        ImageError::UnsupportedRaw { reason, .. } | ImageError::InvalidRaw { reason, .. } => reason,
        other => panic!("expected a RAW refusal, got {other:?}"),
    }
}

#[test]
fn the_pins_parse_and_leave_out_the_files_that_are_not_cc0() {
    let pins = pins();
    assert!(!pins.is_empty());
    for pin in pins {
        assert_eq!(pin.sha256.len(), 64, "{}", pin.name);
        assert!(
            pin.sha256.bytes().all(|b| b.is_ascii_hexdigit()),
            "{}",
            pin.name
        );
        assert!(
            ![
                "RAW_NIKON_D1.NEF",
                "RAW_NIKON_P7000.NRW",
                "RAW_NIKON_D3X.NEF"
            ]
            .contains(&pin.name.as_str()),
            "{}",
            pin.name
        );
    }
}

#[test]
#[ignore = "needs the pinned raw.pixls.us files; see docs/reference/formats/images/decoders-and-beta-formats.md#camera-raw-preview-beta"]
fn every_pinned_file_gives_its_own_preview_or_is_refused_by_name() {
    for pin in pins() {
        let path = corpus_file(&pin);
        match pin.expect.as_str() {
            "converts" => {
                let bytes = fs::read(&path).unwrap();
                let preview = &bytes[pin.offset..pin.offset + pin.length];
                let header = read_header_from_path(&path).unwrap();
                assert_eq!(
                    (header.width, header.height),
                    (pin.width, pin.height),
                    "{}",
                    pin.name
                );
                let image: DecodedImage = decode_from_path(&path).unwrap();
                assert!(image.raw_preview().is_some(), "{}", pin.name);
                let (width, height, pixels) = expected(&pin, preview);
                assert_eq!(
                    (image.width(), image.height()),
                    (width, height),
                    "{}",
                    pin.name
                );
                assert_eq!(image.to_rgba8().2, pixels, "{}", pin.name);
            }
            "not-raw" => {
                let reason = refusal_text(decode_from_path(&path).unwrap_err());
                assert!(
                    reason.contains("doesn't start with a TIFF header"),
                    "{}: {reason}",
                    pin.name
                );
            }
            kind => {
                let reason = refusal_text(decode_from_path(&path).unwrap_err());
                let wanted = match kind {
                    "reduced" => "silently resize",
                    "none" => "no embedded JPEG preview",
                    "high-efficiency" => "High Efficiency",
                    other => panic!("unknown expectation {other}"),
                };
                assert!(reason.contains(wanted), "{}: {reason}", pin.name);
                assert!(
                    reason.contains("export a JPEG or TIFF from your RAW tool"),
                    "{}: {reason}",
                    pin.name
                );
            }
        }
    }
}
