use crate::common::{convert_in as convert, run_args, stderr_of, stdout_of, write_file};

#[path = "../../iqleb-image/tests/support/icon_fixtures.rs"]
mod icons;

fn write_png(dir: &std::path::Path, name: &str, side: u32) -> std::path::PathBuf {
    let path = dir.join(name);
    let mut pixels = image::RgbaImage::new(side, side);
    for (x, y, pixel) in pixels.enumerate_pixels_mut() {
        *pixel = image::Rgba([
            (x * 255 / side) as u8,
            (y * 255 / side) as u8,
            (side % 251) as u8,
            255 - ((x + y) % 120) as u8,
        ]);
    }
    pixels.save(&path).unwrap();
    path
}

fn rgba(path: &std::path::Path) -> Vec<u8> {
    image::open(path).unwrap().to_rgba8().into_raw()
}

#[test]
fn a_256_pixel_png_becomes_an_ico_and_an_icns_that_read_back_exactly() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_png(dir.path(), "source.png", 256);
    for extension in ["ico", "icns"] {
        let made = format!("made.{extension}");
        let output = convert(dir.path(), &["--to", extension, "-o", &made, "source.png"]);
        assert!(
            output.status.success(),
            "{extension}: {}",
            stderr_of(&output)
        );
        let back = format!("back-{extension}.png");
        let output = convert(dir.path(), &["-o", &back, &made]);
        assert!(
            output.status.success(),
            "{extension}: {}",
            stderr_of(&output)
        );
        assert_eq!(rgba(&dir.path().join(&back)), rgba(&input), "{extension}");
        let output = convert(
            dir.path(),
            &[
                "--verify",
                "--to",
                extension,
                "-o",
                &format!("checked.{extension}"),
                "source.png",
            ],
        );
        assert!(
            output.status.success(),
            "{extension}: {}",
            stderr_of(&output)
        );
    }
}

#[test]
fn a_300_pixel_png_is_refused_with_the_size_list_and_leaves_no_file() {
    let dir = tempfile::tempdir().unwrap();
    write_png(dir.path(), "wide.png", 300);
    for (extension, listed) in [
        ("ico", "1 to 256 px wide and 1 to 256 px tall"),
        (
            "icns",
            "16×16, 32×32, 64×64, 128×128, 256×256, 512×512 and 1024×1024 px",
        ),
    ] {
        let made = format!("made.{extension}");
        let output = convert(dir.path(), &["--to", extension, "-o", &made, "wide.png"]);
        assert_eq!(output.status.code(), Some(1), "{extension}");
        let message = stderr_of(&output);
        assert!(message.contains(listed), "{message}");
        assert!(message.contains("300×300 px"), "{message}");
        assert!(message.contains("doesn't resize"), "{message}");
        assert!(!dir.path().join(&made).exists(), "{extension}");
    }
}

#[test]
fn combine_of_three_sizes_makes_one_icon_with_three_entries_smallest_first() {
    let dir = tempfile::tempdir().unwrap();
    for side in [32, 16, 64] {
        write_png(dir.path(), &format!("s{side}.png"), side);
    }
    for extension in ["ico", "icns"] {
        let made = format!("set.{extension}");
        let output = convert(
            dir.path(),
            &["--combine", "-o", &made, "s32.png", "s16.png", "s64.png"],
        );
        assert!(
            output.status.success(),
            "{extension}: {}",
            stderr_of(&output)
        );
        assert!(stdout_of(&output).contains("3 images"));
        let out = format!("out-{extension}");
        let output = convert(
            dir.path(),
            &["--page", "all", "--to", "png", "--output-dir", &out, &made],
        );
        assert!(
            output.status.success(),
            "{extension}: {}",
            stderr_of(&output)
        );
        for (number, side) in [(1, 16u32), (2, 32), (3, 64)] {
            let frame = dir.path().join(format!("{out}/set-{number}.png"));
            let source = dir.path().join(format!("s{side}.png"));
            assert_eq!(rgba(&frame), rgba(&source), "{extension} entry {number}");
        }
    }
}

#[test]
fn combine_checks_every_image_and_refuses_repeated_sizes() {
    let dir = tempfile::tempdir().unwrap();
    write_png(dir.path(), "small.png", 16);
    write_png(dir.path(), "big.png", 300);
    write_png(dir.path(), "twin-a.png", 32);
    write_png(dir.path(), "twin-b.png", 32);
    let made = dir.path().join("set.icns");
    let output = convert(
        dir.path(),
        &["--combine", "-o", "set.icns", "small.png", "big.png"],
    );
    assert_eq!(output.status.code(), Some(1));
    let message = stderr_of(&output);
    assert!(
        message.contains("big.png") && message.contains("300×300 px"),
        "{message}"
    );
    assert!(!made.exists());
    let output = convert(
        dir.path(),
        &["--combine", "-o", "set.icns", "twin-a.png", "twin-b.png"],
    );
    assert_eq!(output.status.code(), Some(1));
    let message = stderr_of(&output);
    assert!(message.contains("both 32×32 px"), "{message}");
    assert!(!made.exists());
}

#[test]
fn combine_names_the_icon_it_writes_and_refuses_other_targets() {
    let dir = tempfile::tempdir().unwrap();
    write_png(dir.path(), "a.png", 16);
    let output = convert(
        dir.path(),
        &["--combine", "--to", "ico", "-o", "out.png", "a.png"],
    );
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr_of(&output).contains("--combine writes an ICO file, so -o must name a .ico file")
    );
    let output = convert(
        dir.path(),
        &["--combine", "--to", "jpg", "-o", "out.jpg", "a.png"],
    );
    assert_eq!(output.status.code(), Some(1));
    assert!(stderr_of(&output).contains("--to must be pdf, ico or icns or left out"));
    let output = convert(
        dir.path(),
        &["--combine", "--page-size", "a4", "-o", "out.ico", "a.png"],
    );
    assert_eq!(output.status.code(), Some(1));
    assert!(stderr_of(&output).contains("only apply to PDF output"));
}

#[test]
fn page_selects_one_icon_entry_and_an_unreadable_entry_fails_alone() {
    let dir = tempfile::tempdir().unwrap();
    let good = icons::gradient(16, 16);
    let bytes = icons::icns(&[
        (b"ic04", vec![b'A', b'R', b'G', b'B', 1, 2, 3]),
        (b"icp4", icons::png(16, 16, &good)),
        (b"icp5", icons::png(32, 32, &icons::gradient(32, 32))),
    ]);
    write_file(dir.path(), "mixed.icns", bytes);
    let out = dir.path().join("out");
    let output = convert(
        dir.path(),
        &[
            "--page",
            "all",
            "--to",
            "png",
            "--output-dir",
            "out",
            "mixed.icns",
        ],
    );
    assert_eq!(output.status.code(), Some(1), "{}", stderr_of(&output));
    assert!(
        stderr_of(&output).contains("ic04"),
        "{}",
        stderr_of(&output)
    );
    assert!(!out.join("mixed-1.png").exists());
    assert_eq!(rgba(&out.join("mixed-2.png")), icons::flat(&good));
    assert_eq!(image::open(out.join("mixed-3.png")).unwrap().width(), 32);
    let one = dir.path().join("one.png");
    let output = convert(dir.path(), &["--page", "1", "-o", "one.png", "mixed.icns"]);
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert_eq!(rgba(&one), icons::flat(&good));
}

#[test]
fn the_formats_listing_names_ico_and_icns_as_inputs_and_outputs_of_every_picture() {
    let output = run_args(&["formats"]);
    let text = stdout_of(&output);
    for extension in [
        "png", "jpeg", "bmp", "tiff", "webp", "gif", "tga", "qoi", "ico", "icns",
    ] {
        let row = text
            .lines()
            .find(|line| line.split_whitespace().next() == Some(extension))
            .unwrap_or_else(|| panic!("{extension} row"));
        assert!(row.contains("ico, icns, pdf"), "{row}");
    }
}

fn cmyk_psd(side: u32) -> Vec<u8> {
    let mut bytes = b"8BPS\0\x01\0\0\0\0\0\0\0\x04".to_vec();
    bytes.extend_from_slice(&side.to_be_bytes());
    bytes.extend_from_slice(&side.to_be_bytes());
    bytes.extend_from_slice(&[0, 8, 0, 4]);
    bytes.extend_from_slice(&[0; 14]);
    bytes.resize(bytes.len() + (side * side * 4) as usize, 120);
    bytes
}

#[test]
fn combining_a_cmyk_picture_with_fail_on_loss_exits_with_the_loss_code_and_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    write_png(dir.path(), "small.png", 16);
    write_file(dir.path(), "art.psd", cmyk_psd(32));
    for name in ["set.ico", "set.icns"] {
        let arguments = ["--combine", "-o", name, "art.psd", "small.png"];
        let strict = [&["--fail-on-loss"][..], &arguments].concat();
        let output = convert(dir.path(), &strict);
        assert_eq!(output.status.code(), Some(3), "{}", stderr_of(&output));
        assert!(stderr_of(&output).contains("colorModeConverted"));
        assert!(!dir.path().join(name).exists());
        assert!(convert(dir.path(), &arguments).status.success());
    }
}
