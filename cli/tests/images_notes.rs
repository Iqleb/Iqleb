use super::images_support::{flat, gradient, icc_fixtures, write_image};
use crate::common::{iqleb, run_on_last, stderr_of};
use iqleb_image::DecodedImage;

fn pixels_after_a_noted_flattening(
    image: &DecodedImage,
    to: &str,
    expected: &str,
) -> (u32, u32, Vec<u8>) {
    let dir = tempfile::tempdir().unwrap();
    let input = write_image(dir.path(), "clear.png", image);
    let out = dir.path().join(format!("clear.{to}"));

    let output = run_on_last(&["convert"], &input, &["--to", to, "-o"], &out);
    let stderr = stderr_of(&output);
    assert!(output.status.success(), "{to}: {stderr}");
    assert!(stderr.contains(&format!("note: {expected}")), "{stderr}");

    let output = run_on_last(
        &["convert", "--json"],
        &input,
        &["--to", to, "-o"],
        dir.path().join(format!("clear-json.{to}")),
    );
    assert!(output.status.success(), "{to}: {}", stderr_of(&output));
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let note = value["results"][0]["notes"][0].as_str().unwrap_or_default();
    assert!(note.starts_with(expected), "{value}");
    iqleb_image::decode_from_path(&out).unwrap().to_rgba8()
}

#[test]
fn transparency_flattened_onto_white_is_noted_in_human_and_json_output() {
    let clear = flat(8, [255, 0, 0, 0]);
    let (_, _, rgba) = pixels_after_a_noted_flattening(&clear, "jpg", "Flattened transparency");
    assert!(rgba[..3].iter().all(|&c| c > 250), "{:?}", &rgba[..4]);
}

#[test]
fn partial_alpha_blended_onto_white_for_gif_is_noted_in_human_and_json_output() {
    let faint = flat(1, [0, 0, 0, 1]);
    let (_, _, rgba) =
        pixels_after_a_noted_flattening(&faint, "gif", "Flattened partial transparency");
    assert_eq!(rgba, [254, 254, 254, 255]);
}

#[test]
fn strip_metadata_drops_exif_and_keeps_the_colour_profile() {
    let dir = tempfile::tempdir().unwrap();
    let profile = icc_fixtures::rgb_profile();
    let input = dir.path().join("photo.jpg");
    std::fs::write(
        &input,
        icc_fixtures::with_exif(&icc_fixtures::tagged_jpeg(&profile)),
    )
    .unwrap();
    for ext in ["png", "jpg", "webp", "tiff"] {
        let out = dir.path().join(format!("stripped.{ext}"));
        let output = run_on_last(&["convert"], &input, &["--strip-metadata", "-o"], &out);
        assert!(output.status.success(), "stderr: {}", stderr_of(&output));
        let bytes = std::fs::read(&out).unwrap();
        assert!(!bytes.windows(4).any(|w| w == b"Exif"), "{ext}");
        assert_eq!(
            icc_fixtures::profile_of(&bytes).as_deref(),
            Some(&profile[..]),
            "{ext}"
        );
    }
}

#[test]
fn camera_data_left_behind_is_noted_with_every_flag_and_is_no_loss() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("photo.jpg");
    let out = dir.path().join("photo.png");
    let maker = b"Exif\0\0MM\0\x2a\0\0\0\x08\0\x01\x01\x0f\0\x02\0\0\0\x04Acm\0\0\0\0\0";
    let segment = [&[0xff, 0xe1, 0, maker.len() as u8 + 2], maker.as_slice()].concat();
    let jpeg = icc_fixtures::tagged_jpeg(&icc_fixtures::rgb_profile());
    std::fs::write(&input, [&jpeg[..2], &segment, &jpeg[2..]].concat()).unwrap();
    for flags in [&[][..], &["--strip-metadata"], &["--fail-on-loss"]] {
        let output = iqleb()
            .args(["convert", "--overwrite"])
            .arg(&input)
            .args(flags)
            .arg("-o")
            .arg(&out)
            .output()
            .expect("run iqleb");
        let stderr = stderr_of(&output);
        assert!(output.status.success(), "{flags:?}: {stderr}");
        assert!(
            stderr.contains("note: EXIF data, such as camera, date and place, is not carried"),
            "{flags:?}: {stderr}"
        );
    }
}

#[test]
fn gif_and_bmp_output_notes_the_dropped_colour_profile() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("shot.png");
    let tagged =
        icc_fixtures::tagged_png(image::ExtendedColorType::Rgb8, &icc_fixtures::rgb_profile());
    std::fs::write(&input, tagged).unwrap();
    for ext in ["gif", "bmp"] {
        let out = dir.path().join(format!("shot.{ext}"));
        let output = run_on_last(&["convert"], &input, &["-o"], &out);
        assert!(output.status.success(), "stderr: {}", stderr_of(&output));
        let stderr = stderr_of(&output);
        assert!(
            stderr.contains("note: Colour profile dropped; colours may shift."),
            "{ext}: {stderr}"
        );
    }
}

#[test]
fn a_cicp_tagged_png_notes_the_dropped_colour_tags_in_stderr_and_json() {
    let dir = tempfile::tempdir().unwrap();
    let plain = write_image(dir.path(), "plain.png", &gradient(4, 4));
    let mut bytes = std::fs::read(&plain).unwrap();
    bytes.splice(33..33, *b"\x00\x00\x00\x04cICP\t\x10\x00\x01M##\xfe");
    let tagged = dir.path().join("pq.png");
    std::fs::write(&tagged, bytes).unwrap();
    let note = "Colour profile dropped; colours may shift.";
    for (input, noted) in [(&tagged, true), (&plain, false)] {
        let output = iqleb()
            .args(["convert", "--json", "--strip-metadata"])
            .arg(input)
            .args(["--to", "jpeg", "-o"])
            .arg(dir.path().join("out.jpg"))
            .arg("--overwrite")
            .output()
            .expect("run iqleb");
        assert!(output.status.success(), "stderr: {}", stderr_of(&output));
        let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        let notes = &value["results"][0]["notes"];
        assert_eq!(
            notes.as_array().is_some_and(|n| n == &[note]),
            noted,
            "{value}"
        );
    }
    let output = run_on_last(
        &["convert"],
        &tagged,
        &["--to", "bmp", "-o"],
        dir.path().join("out.bmp"),
    );
    assert!(stderr_of(&output).contains(&format!("note: {note}")));
}
