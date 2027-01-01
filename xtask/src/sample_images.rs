use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};

use image::codecs::gif::GifEncoder;
use image::codecs::jpeg::JpegEncoder;
use image::codecs::webp::WebPEncoder;
use image::{Delay, DynamicImage, ExtendedColorType, Frame, ImageFormat, RgbImage, RgbaImage};
use iqleb_formats::{allowed_outputs, menu_label_for, Family, InputFormat, INPUT_EXTENSIONS};

const USAGE: &str = "\
usage: cargo xtask gen-sample-images [--out-dir <dir>]

  --out-dir  Directory to write the fixtures into. Default:
             <repo>/data/test_datasets/images, which .gitignore already
             excludes — these are regenerated, not committed.

Writes one sample.<ext> per image extension Iqleb reads, plus the special
cases the manual Windows 11 pass needs: a gradient photo whose JPEG size
actually responds to --quality, a JPEG carrying EXIF Orientation=6, a
three-frame animated GIF, an uppercase-extension copy, and a malformed .docx
whose DOCX conversions must refuse it. MANIFEST.md in the output directory says what each is for.";

const FIXTURE_JPEG_QUALITY: u8 = 75;

const PATTERN_EDGE: u32 = 64;

const PHOTO_WIDTH: u32 = 640;
const PHOTO_HEIGHT: u32 = 480;

const ORIENTED_WIDTH: u32 = 96;
const ORIENTED_HEIGHT: u32 = 64;

pub(crate) fn run(args: &[String]) -> Result<(), String> {
    let repo_root = &crate::repo_root()?;
    let mut out_dir = repo_root.join("data/test_datasets/images");

    let mut iter = args.iter();
    while let Some(flag) = iter.next() {
        match flag.as_str() {
            "--out-dir" => {
                out_dir = PathBuf::from(
                    iter.next()
                        .ok_or_else(|| format!("--out-dir needs a value\n{USAGE}"))?,
                )
            }
            other => return Err(format!("unknown flag '{other}'\n{USAGE}")),
        }
    }

    let written = generate(&out_dir)?;

    println!("Sample images written to {}", out_dir.display());
    for name in &written {
        println!("  {name}");
    }
    println!(
        "{} files. What each one is for: {}",
        written.len(),
        out_dir.join("MANIFEST.md").display()
    );
    Ok(())
}

fn generate(out_dir: &Path) -> Result<Vec<String>, String> {
    fs::create_dir_all(out_dir).map_err(|e| format!("creating {}: {e}", out_dir.display()))?;

    let mut written = Vec::new();
    let base = DynamicImage::ImageRgb8(pattern(PATTERN_EDGE, PATTERN_EDGE));

    for ext in image_extensions() {
        let name = format!("sample.{ext}");
        write_image(&out_dir.join(&name), &base)?;
        written.push(name);
    }

    write_image(&out_dir.join("UPPERCASE.PNG"), &base)?;
    written.push("UPPERCASE.PNG".to_string());

    let photo = DynamicImage::ImageRgb8(photo(PHOTO_WIDTH, PHOTO_HEIGHT));
    write_image(&out_dir.join("photo.jpg"), &photo)?;
    written.push("photo.jpg".to_string());

    let oriented = DynamicImage::ImageRgb8(pattern(ORIENTED_WIDTH, ORIENTED_HEIGHT));
    let jpeg = encode_jpeg(&oriented)?;
    fs::write(
        out_dir.join("oriented.jpg"),
        with_exif_orientation(&jpeg, 6)?,
    )
    .map_err(|e| format!("writing oriented.jpg: {e}"))?;
    written.push("oriented.jpg".to_string());

    write_animated_gif(&out_dir.join("animated.gif"))?;
    written.push("animated.gif".to_string());

    fs::write(
        out_dir.join("control.docx"),
        b"Not a Word document. The menu comes from the extension; converting must refuse this file.\n"
            .as_slice(),
    )
    .map_err(|e| format!("writing control.docx: {e}"))?;
    written.push("control.docx".to_string());

    fs::write(out_dir.join("MANIFEST.md"), manifest_md())
        .map_err(|e| format!("writing MANIFEST.md: {e}"))?;
    written.push("MANIFEST.md".to_string());

    Ok(written)
}

fn image_extensions() -> Vec<&'static str> {
    INPUT_EXTENSIONS
        .iter()
        .copied()
        .filter(|ext| InputFormat::from_extension(ext).is_some_and(|f| f.family() == Family::Image))
        .collect()
}

fn pattern(width: u32, height: u32) -> RgbImage {
    let mut img = RgbImage::new(width, height);
    for (x, y, pixel) in img.enumerate_pixels_mut() {
        *pixel = image::Rgb([
            (x * 255 / width.max(1)) as u8,
            (y * 255 / height.max(1)) as u8,
            64,
        ]);
    }
    let marker = (width.min(height) / 5).max(2);
    for y in 0..marker {
        for x in 0..marker {
            img.put_pixel(x, y, image::Rgb([0, 0, 255]));
            img.put_pixel(width - 1 - x, y, image::Rgb([255, 255, 255]));
        }
    }
    img
}

fn photo(width: u32, height: u32) -> RgbImage {
    let mut state: u32 = 0x1379_2f4b;
    let mut next = move || {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (state >> 24) as u8
    };
    let mut img = RgbImage::new(width, height);
    for y in 0..height {
        for x in 0..width {
            let base = [
                (x * 255 / width) as u8,
                (y * 255 / height) as u8,
                ((x + y) * 255 / (width + height)) as u8,
            ];
            let noise = next() as i16 - 128;
            let mix = |c: u8| (c as i16 + noise / 4).clamp(0, 255) as u8;
            img.put_pixel(x, y, image::Rgb([mix(base[0]), mix(base[1]), mix(base[2])]));
        }
    }
    img
}

fn write_animated_gif(path: &Path) -> Result<(), String> {
    let mut buffer = Cursor::new(Vec::new());
    {
        let mut encoder = GifEncoder::new(&mut buffer);
        let frames: Vec<Frame> = (0..3u32)
            .map(|i| {
                let mut canvas = RgbaImage::from_pixel(
                    PATTERN_EDGE,
                    PATTERN_EDGE,
                    image::Rgba([16, 16, 16, 255]),
                );
                let block = PATTERN_EDGE / 4;
                let color = match i {
                    0 => image::Rgba([255, 64, 64, 255]),
                    1 => image::Rgba([64, 255, 64, 255]),
                    _ => image::Rgba([64, 64, 255, 255]),
                };
                for y in 0..block {
                    for x in 0..block {
                        canvas.put_pixel(i * block + x, i * block + y, color);
                    }
                }
                Frame::from_parts(canvas, 0, 0, Delay::from_numer_denom_ms(500, 1))
            })
            .collect();
        encoder
            .encode_frames(frames)
            .map_err(|e| format!("encoding {}: {e}", path.display()))?;
    }
    fs::write(path, buffer.into_inner()).map_err(|e| format!("writing {}: {e}", path.display()))
}

fn write_image(path: &Path, img: &DynamicImage) -> Result<(), String> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .ok_or_else(|| format!("{} has no extension", path.display()))?;

    let bytes = match ext.as_str() {
        "jpg" | "jpeg" | "jfif" => encode_jpeg(img)?,
        "webp" => {
            let rgba = img.to_rgba8();
            let mut buffer = Cursor::new(Vec::new());
            WebPEncoder::new_lossless(&mut buffer)
                .encode(
                    rgba.as_raw(),
                    rgba.width(),
                    rgba.height(),
                    ExtendedColorType::Rgba8,
                )
                .map_err(|e| format!("encoding {}: {e}", path.display()))?;
            buffer.into_inner()
        }
        "qoi" => encode_qoi(img),
        "ico" => encode_ico(img)?,
        "icns" => encode_icns(img)?,
        "svg" => encode_svg(img),
        "psd" | "psb" => encode_psd(img, ext == "psb"),
        "dng" | "cr2" | "cr3" | "nef" | "nrw" | "pef" | "srw" => encode_raw(img, &ext)?,
        other => {
            let format = ImageFormat::from_extension(other)
                .ok_or_else(|| format!("no encoder for .{other} ({})", path.display()))?;
            let mut buffer = Cursor::new(Vec::new());
            img.write_to(&mut buffer, format)
                .map_err(|e| format!("encoding {}: {e}", path.display()))?;
            buffer.into_inner()
        }
    };
    fs::write(path, bytes).map_err(|e| format!("writing {}: {e}", path.display()))
}

fn encode_svg(img: &DynamicImage) -> Vec<u8> {
    let (width, height) = (img.width(), img.height());
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}\" height=\"{height}\"><rect width=\"{width}\" height=\"{height}\" fill=\"#4080c0\"/><circle cx=\"{}\" cy=\"{}\" r=\"{}\" fill=\"#f0c040\"/></svg>",
        width / 2,
        height / 2,
        width.min(height) / 3
    )
    .into_bytes()
}

fn encode_icon_png(img: &DynamicImage) -> Result<Vec<u8>, String> {
    let mut buffer = Cursor::new(Vec::new());
    img.write_to(&mut buffer, ImageFormat::Png)
        .map_err(|e| format!("encoding icon PNG: {e}"))?;
    Ok(buffer.into_inner())
}

fn encode_ico(img: &DynamicImage) -> Result<Vec<u8>, String> {
    let png = encode_icon_png(img)?;
    let mut out = vec![0, 0, 1, 0, 1, 0];
    out.extend_from_slice(&[img.width() as u8, img.height() as u8, 0, 0, 1, 0, 32, 0]);
    out.extend_from_slice(&(png.len() as u32).to_le_bytes());
    out.extend_from_slice(&22u32.to_le_bytes());
    out.extend_from_slice(&png);
    Ok(out)
}

fn encode_icns(img: &DynamicImage) -> Result<Vec<u8>, String> {
    let png = encode_icon_png(img)?;
    let mut out = b"icns".to_vec();
    out.extend_from_slice(&(16 + png.len() as u32).to_be_bytes());
    out.extend_from_slice(b"icp6");
    out.extend_from_slice(&(8 + png.len() as u32).to_be_bytes());
    out.extend_from_slice(&png);
    Ok(out)
}

fn encode_psd(img: &DynamicImage, large: bool) -> Vec<u8> {
    let rgb = img.to_rgb8();
    let mut out = b"8BPS".to_vec();
    out.extend_from_slice(&[0, 1 + u8::from(large), 0, 0, 0, 0, 0, 0, 0, 3]);
    out.extend_from_slice(&rgb.height().to_be_bytes());
    out.extend_from_slice(&rgb.width().to_be_bytes());
    out.extend_from_slice(&[0, 8, 0, 3]);
    out.extend_from_slice(&[0; 8]);
    out.extend(std::iter::repeat_n(0, if large { 8 } else { 4 }));
    out.extend_from_slice(&[0, 0]);
    for channel in 0..3 {
        out.extend(rgb.pixels().map(|pixel| pixel[channel]));
    }
    out
}

fn raw_entry(tag: u16, kind: u16, count: u32, value: u32) -> Vec<u8> {
    [
        tag.to_le_bytes().as_slice(),
        &kind.to_le_bytes(),
        &count.to_le_bytes(),
        &value.to_le_bytes(),
    ]
    .concat()
}

fn raw_directory(entries: &[Vec<u8>]) -> Vec<u8> {
    [
        (entries.len() as u16).to_le_bytes().as_slice(),
        &entries.concat(),
        &[0; 4],
    ]
    .concat()
}

fn raw_tiff(entries: &[Vec<u8>], tail: &[u8]) -> Vec<u8> {
    let mut out = b"II*\0".to_vec();
    out.extend_from_slice(&8u32.to_le_bytes());
    out.extend_from_slice(&raw_directory(entries));
    out.extend_from_slice(tail);
    out
}

fn raw_box(kind: &[u8; 4], payload: &[u8]) -> Vec<u8> {
    [
        (payload.len() as u32 + 8).to_be_bytes().as_slice(),
        kind,
        payload,
    ]
    .concat()
}

fn encode_raw(img: &DynamicImage, ext: &str) -> Result<Vec<u8>, String> {
    let jpeg = encode_jpeg(img)?;
    let (width, height) = (img.width(), img.height());
    let model = u32::from_le_bytes(*b"IQ\0\0");
    if ext == "cr3" {
        let identity = raw_tiff(&[raw_entry(272, 2, 3, model)], &[]);
        let size = raw_tiff(
            &[
                raw_entry(0xA002, 4, 1, width),
                raw_entry(0xA003, 4, 1, height),
            ],
            &[],
        );
        let canon = [
            &[
                0x85, 0xc0, 0xb6, 0x87, 0x82, 0x0f, 0x11, 0xe0, 0x81, 0x11, 0xf4, 0xce, 0x46, 0x2b,
                0x6a, 0x48,
            ][..],
            &raw_box(b"CMT1", &identity),
            &raw_box(b"CMT2", &size),
        ]
        .concat();
        let ftyp = raw_box(b"ftyp", b"crx \0\0\0\x01crx isom");
        let track = |offset: u64| {
            let entry = [
                &[0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 120][..],
                b"CRAW",
                &[0; 6],
                &1u16.to_be_bytes(),
                &[0; 16],
                &(width as u16).to_be_bytes(),
                &(height as u16).to_be_bytes(),
            ]
            .concat();
            let sizes = [
                &[0u8; 4][..],
                &(jpeg.len() as u32).to_be_bytes(),
                &1u32.to_be_bytes(),
            ]
            .concat();
            let offsets = [&[0, 0, 0, 0, 0, 0, 0, 1][..], &offset.to_be_bytes()].concat();
            let table = [
                raw_box(b"stsd", &entry),
                raw_box(b"stsz", &sizes),
                raw_box(b"co64", &offsets),
            ]
            .concat();
            raw_box(
                b"trak",
                &raw_box(b"mdia", &raw_box(b"minf", &raw_box(b"stbl", &table))),
            )
        };
        let meta = raw_box(b"uuid", &canon);
        let probe = raw_box(b"moov", &[meta.clone(), track(0)].concat());
        let data = (ftyp.len() + probe.len() + 8) as u64;
        let moov = raw_box(b"moov", &[meta, track(data)].concat());
        return Ok([ftyp, moov, raw_box(b"mdat", &jpeg)].concat());
    }
    let preview_at = 8 + 2 + 5 * 12 + 4;
    let jpeg_at = preview_at + 2 + 6 * 12 + 4;
    let preview = raw_directory(&[
        raw_entry(256, 4, 1, width),
        raw_entry(257, 4, 1, height),
        raw_entry(259, 3, 1, 7),
        raw_entry(262, 3, 1, 6),
        raw_entry(273, 4, 1, jpeg_at as u32),
        raw_entry(279, 4, 1, jpeg.len() as u32),
    ]);
    Ok(raw_tiff(
        &[
            raw_entry(256, 4, 1, width),
            raw_entry(257, 4, 1, height),
            raw_entry(262, 3, 1, 32803),
            raw_entry(272, 2, 3, model),
            raw_entry(330, 4, 1, preview_at as u32),
        ],
        &[preview, jpeg].concat(),
    ))
}

fn encode_qoi(img: &DynamicImage) -> Vec<u8> {
    let rgb = img.to_rgb8();
    let mut out = b"qoif".to_vec();
    out.extend_from_slice(&rgb.width().to_be_bytes());
    out.extend_from_slice(&rgb.height().to_be_bytes());
    out.extend_from_slice(&[3, 0]);
    for pixel in rgb.pixels() {
        out.push(0xFE);
        out.extend_from_slice(&pixel.0);
    }
    out.extend_from_slice(&[0, 0, 0, 0, 0, 0, 0, 1]);
    out
}

fn encode_jpeg(img: &DynamicImage) -> Result<Vec<u8>, String> {
    let mut buffer = Cursor::new(Vec::new());
    JpegEncoder::new_with_quality(&mut buffer, FIXTURE_JPEG_QUALITY)
        .encode_image(img)
        .map_err(|e| format!("encoding JPEG: {e}"))?;
    Ok(buffer.into_inner())
}

fn with_exif_orientation(jpeg: &[u8], orientation: u16) -> Result<Vec<u8>, String> {
    if jpeg.len() < 2 || jpeg[0] != 0xFF || jpeg[1] != 0xD8 {
        return Err("the encoder did not produce a JPEG starting with SOI".to_string());
    }
    let mut payload = Vec::new();
    payload.extend_from_slice(b"Exif\0\0");
    payload.extend_from_slice(b"II");
    payload.extend_from_slice(&42u16.to_le_bytes());
    payload.extend_from_slice(&8u32.to_le_bytes());
    payload.extend_from_slice(&1u16.to_le_bytes());
    payload.extend_from_slice(&0x0112u16.to_le_bytes());
    payload.extend_from_slice(&3u16.to_le_bytes());
    payload.extend_from_slice(&1u32.to_le_bytes());
    payload.extend_from_slice(&orientation.to_le_bytes());
    payload.extend_from_slice(&[0, 0]);
    payload.extend_from_slice(&0u32.to_le_bytes());

    let length = u16::try_from(payload.len() + 2)
        .map_err(|_| "the EXIF segment does not fit a JPEG marker".to_string())?;

    let mut out = Vec::with_capacity(jpeg.len() + payload.len() + 4);
    out.extend_from_slice(&jpeg[..2]);
    out.extend_from_slice(&[0xFF, 0xE1]);
    out.extend_from_slice(&length.to_be_bytes());
    out.extend_from_slice(&payload);
    out.extend_from_slice(&jpeg[2..]);
    Ok(out)
}

fn manifest_md() -> String {
    let mut rows = String::new();
    for ext in image_extensions() {
        rows.push_str(&format!(
            "| `sample.{ext}` | {PATTERN_EDGE}×{PATTERN_EDGE} ramp with corner markers | 1 — the menu appears on `.{ext}` |\n"
        ));
    }
    let docx_targets = allowed_outputs(InputFormat::Docx)
        .iter()
        .map(|&output| format!("**{}**", menu_label_for(&[InputFormat::Docx], output)))
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "# Image fixtures

Generated by `cargo xtask gen-sample-images`; regenerate rather than edit.
Nothing here is committed — `.gitignore` excludes `data/test_datasets/*`
apart from `sample/`.

What each file is for, by check number in
[`docs/platform/win11-image-testing.md`](../../../docs/platform/win11-image-testing.md):

| File | What it is | Check |
|---|---|---|
{rows}\
| `UPPERCASE.PNG` | the same pattern, uppercase extension | 1 — extension matching is case-insensitive (the stem differs too, because NTFS is) |
| `photo.jpg` | {PHOTO_WIDTH}×{PHOTO_HEIGHT} gradient with pseudo-noise | 4 — file size responds to quality; a flat color would not |
| `oriented.jpg` | {ORIENTED_WIDTH}×{ORIENTED_HEIGHT}, EXIF `Orientation=6` | 4 — rotation is baked into the pixels ({ORIENTED_HEIGHT}×{ORIENTED_WIDTH} out) and no EXIF survives |
| `animated.gif` | 3 frames, 500 ms apart | 3 — the app reports the frame count; `--page all` fans it out |
| `control.docx` | not a Word document, just the extension | 1 — the menu appears with the DOCX targets ({docx_targets}), not the image ones; converting must refuse this file |

Every image is deterministic: regenerating overwrites these with identical
bytes.
"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_image_extension_gets_a_fixture() {
        let dir = tempfile::tempdir().unwrap();
        let written = generate(dir.path()).unwrap();

        let extensions = image_extensions();
        assert_eq!(
            extensions.len(),
            28,
            "the image family changed size; update docs/platform/win11-image-testing.md too"
        );
        for ext in extensions {
            let name = format!("sample.{ext}");
            assert!(
                written.contains(&name),
                "no fixture was generated for .{ext}"
            );
            assert!(dir.path().join(&name).is_file(), "{name} was not written");
        }
    }

    #[test]
    fn every_fixture_is_a_distinct_file() {
        let dir = tempfile::tempdir().unwrap();
        let written = generate(dir.path()).unwrap();

        let mut folded: Vec<String> = written.iter().map(|n| n.to_lowercase()).collect();
        folded.sort();
        let before = folded.len();
        folded.dedup();
        assert_eq!(
            folded.len(),
            before,
            "two fixture names differ only in case, so they are one file on Windows"
        );
        assert_eq!(
            fs::read_dir(dir.path()).unwrap().count(),
            written.len(),
            "the directory holds fewer files than were reported written"
        );
    }

    #[test]
    fn every_fixture_decodes_as_the_format_its_extension_claims() {
        let dir = tempfile::tempdir().unwrap();
        generate(dir.path()).unwrap();

        for name in image_extensions()
            .iter()
            .map(|ext| format!("sample.{ext}"))
            .chain(["UPPERCASE.PNG", "photo.jpg", "oriented.jpg", "animated.gif"].map(String::from))
        {
            let path = dir.path().join(&name);
            let extension = name.rsplit('.').next().unwrap();
            let magic: &[u8] = match extension {
                "svg" => b"<svg",
                "qoi" => b"qoif",
                "ico" => &[0, 0, 1, 0, 1, 0],
                "icns" => b"icns",
                "psd" | "psb" => b"8BPS",
                "dng" | "cr2" | "cr3" | "nef" | "nrw" | "pef" | "srw" => b"II*\0",
                _ => b"",
            };
            if !magic.is_empty() {
                let bytes = fs::read(&path).unwrap();
                let raw_in_mp4 = magic == b"II*\0" && bytes[4..8] == *b"ftyp";
                assert!(bytes.starts_with(magic) || raw_in_mp4, "{name}");
                continue;
            }
            let reader = image::ImageReader::open(&path)
                .unwrap()
                .with_guessed_format()
                .unwrap();
            let guessed = reader
                .format()
                .unwrap_or_else(|| panic!("{name} is not a recognizable image"));
            let claimed = ImageFormat::from_path(&path).unwrap();
            assert_eq!(guessed, claimed, "{name} does not hold {claimed:?} data");
            reader
                .decode()
                .unwrap_or_else(|e| panic!("{name} does not decode: {e}"));
        }
    }

    #[test]
    fn the_oriented_fixture_declares_orientation_6_and_still_decodes() {
        let dir = tempfile::tempdir().unwrap();
        generate(dir.path()).unwrap();
        let bytes = fs::read(dir.path().join("oriented.jpg")).unwrap();

        assert_eq!(
            &bytes[..4],
            &[0xFF, 0xD8, 0xFF, 0xE1],
            "APP1 must follow SOI"
        );
        assert!(
            bytes.windows(6).any(|w| w == b"Exif\0\0"),
            "no EXIF identifier in the segment"
        );
        assert!(
            bytes
                .windows(12)
                .any(|w| w
                    == [0x12, 0x01, 0x03, 0x00, 0x01, 0x00, 0x00, 0x00, 0x06, 0x00, 0x00, 0x00]),
            "no Orientation=6 entry in the IFD"
        );

        let decoded = image::open(dir.path().join("oriented.jpg")).unwrap();
        assert_eq!(
            (decoded.width(), decoded.height()),
            (ORIENTED_WIDTH, ORIENTED_HEIGHT),
            "the stored pixels are unrotated; only the EXIF tag asks for the rotation"
        );
    }

    #[test]
    fn the_animation_holds_three_frames() {
        use image::AnimationDecoder;

        let dir = tempfile::tempdir().unwrap();
        generate(dir.path()).unwrap();
        let file =
            std::io::BufReader::new(fs::File::open(dir.path().join("animated.gif")).unwrap());
        let frames = image::codecs::gif::GifDecoder::new(file)
            .unwrap()
            .into_frames()
            .collect_frames()
            .unwrap();
        assert_eq!(frames.len(), 3);
    }

    #[test]
    fn generating_twice_produces_identical_bytes() {
        let first = tempfile::tempdir().unwrap();
        let second = tempfile::tempdir().unwrap();
        let names = generate(first.path()).unwrap();
        generate(second.path()).unwrap();

        for name in names {
            assert_eq!(
                fs::read(first.path().join(&name)).unwrap(),
                fs::read(second.path().join(&name)).unwrap(),
                "{name} differs between runs"
            );
        }
    }
}
