use super::images_support::{
    animated_gif, brightest_channel, flat, gradient, multipage_tiff, write_image,
};
use crate::common::{inspect_json, iqleb, run_between, run_on, run_on_last, stderr_of, stdout_of};
use std::time::Duration;

#[test]
fn single_frame_page_all_summary_is_singular() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_image(dir.path(), "still.gif", &flat(8, [200, 10, 10, 255]));
    let frames = dir.path().join("frames");

    let output = run_on_last(
        &["convert"],
        &input,
        &["--page", "all", "--to", "png", "--output-dir"],
        &frames,
    );
    assert!(output.status.success(), "stderr: {}", stderr_of(&output));

    let stdout = stdout_of(&output);
    assert!(stdout.contains("1 frame converted"), "{stdout}");
}

#[test]
fn inspect_json_describes_an_image() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_image(dir.path(), "photo.png", &gradient(24, 12));

    let value = inspect_json(&input);
    assert_eq!(value["format"], "png");
    assert_eq!(value["family"], "image");
    assert_eq!(value["image"]["width"], 24);
    assert_eq!(value["image"]["height"], 12);
    assert_eq!(value["image"]["colorType"], "RGBA8");
    assert_eq!(value["image"]["frames"], 1);
    assert!(value["columns"].as_array().unwrap().is_empty());
    assert!(value["rowCount"].is_null());
    assert!(value["sample"].as_array().unwrap().is_empty());
}

#[test]
fn inspect_prints_size_and_colour_for_an_image() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_image(dir.path(), "photo.png", &gradient(24, 12));

    let output = run_on(&["inspect"], &input);
    assert!(output.status.success());
    let stdout = stdout_of(&output);
    assert!(stdout.contains("format:  PNG"), "{stdout}");
    assert!(stdout.contains("24×12"), "{stdout}");
    assert!(stdout.contains("RGBA8"), "{stdout}");
    assert!(!stdout.contains("columns:"), "{stdout}");
    assert!(!stdout.contains("rows:"), "{stdout}");
}

#[test]
fn inspect_reports_the_frame_count_of_an_animation() {
    let dir = tempfile::tempdir().unwrap();
    let input = animated_gif(dir.path(), "anim.gif");

    let value = inspect_json(&input);
    assert_eq!(value["image"]["frames"], 3);

    let output = run_on(&["inspect"], &input);
    let stdout = stdout_of(&output);
    assert!(stdout.contains("frames:  3"), "{stdout}");
    let stderr = stderr_of(&output);
    assert!(stderr.contains("--page all"), "{stderr}");
}

#[test]
fn a_multi_frame_conversion_keeps_the_first_frame_and_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let input = animated_gif(dir.path(), "anim.gif");
    let out = dir.path().join("anim.png");

    let output = run_on_last(&["convert"], &input, &["--to", "png", "-o"], &out);
    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    let stderr = stderr_of(&output);
    assert!(stderr.contains("3 frames"), "{stderr}");
    assert!(stderr.contains("--page all"), "{stderr}");

    let (_, _, rgba) = iqleb_image::decode_from_path(&out).unwrap().to_rgba8();
    assert!(
        rgba[0] > rgba[1] && rgba[0] > rgba[2],
        "expected the red frame"
    );

    let still = write_image(dir.path(), "still.png", &gradient(8, 8));
    let output = run_on_last(
        &["convert"],
        &still,
        &["--to", "jpg", "-o"],
        dir.path().join("still.jpg"),
    );
    assert!(output.status.success());
    assert!(
        !stderr_of(&output).contains("frames"),
        "a still image must not be told about frames"
    );
}

#[test]
fn page_selects_one_frame_by_index() {
    let dir = tempfile::tempdir().unwrap();
    let input = animated_gif(dir.path(), "anim.gif");

    for (index, channel) in [("0", 0usize), ("1", 1), ("2", 2)] {
        let out = dir.path().join(format!("frame{index}.png"));
        let output = run_on_last(
            &["convert"],
            &input,
            &["--to", "png", "--page", index, "-o"],
            &out,
        );
        assert!(
            output.status.success(),
            "--page {index}: {}",
            stderr_of(&output)
        );
        assert_eq!(
            brightest_channel(&out),
            channel,
            "--page {index} decoded the wrong frame"
        );
    }
}

#[test]
fn a_page_past_the_end_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let still = write_image(dir.path(), "photo.png", &flat(8, [220, 30, 30, 255]));
    let still_output = dir.path().join("wrong-page.png");
    let output = run_on_last(
        &["convert"],
        &still,
        &["--to", "png", "--page", "1", "-o"],
        &still_output,
    );
    let stderr = stderr_of(&output);
    assert!(!output.status.success(), "{stderr}");
    assert!(
        stderr.contains(&format!(
            "Frame index 1 is out of range — '{}' has 1 frame.",
            still.display()
        )),
        "{stderr}"
    );

    let input = animated_gif(dir.path(), "anim.gif");

    let output = run_between(&["convert"], &input, &["--to", "png", "--page", "7"]);
    assert!(!output.status.success());
    let stderr = stderr_of(&output);
    assert!(
        stderr.contains(&format!(
            "Frame index 7 is out of range — '{}' has 3 frames.",
            input.display()
        )),
        "{stderr}"
    );
}

#[test]
fn invalid_page_selector_names_the_option_value_not_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let input = animated_gif(dir.path(), "anim.gif");
    for given in ["abc", "-1", "99999999999999999999"] {
        let page = format!("--page={given}");
        let target = ["--to", "png", page.as_str(), "-o"];
        let output = run_on_last(&["convert"], &input, &target, dir.path().join("p.png"));
        assert_eq!(output.status.code(), Some(1), "{given}");
        let stderr = stderr_of(&output);
        assert!(stderr.contains(&format!("'{given}' is")), "{stderr}");
        assert!(
            stderr.contains("not a valid frame number (whole number from 0)"),
            "{stderr}"
        );
        assert!(
            stderr.contains(
                "(--page 0 for the first or --page all for every one on the command line)"
            ),
            "{stderr}"
        );
        assert!(!stderr.contains("isn't valid"), "{stderr}");
        assert!(!stderr.contains("named"), "{stderr}");

        let output = run_on_last(
            &["convert", "--json"],
            &input,
            &target,
            dir.path().join("p.png"),
        );
        assert_eq!(output.status.code(), Some(1), "{given}");
        let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(
            value["results"][0]["errorKind"], "invalid-page-selector",
            "{value}"
        );
    }
}

#[test]
fn page_all_with_output_flag_is_worded_for_frames_not_sheets() {
    let dir = tempfile::tempdir().unwrap();
    let input = animated_gif(dir.path(), "anim.gif");
    let output = run_on_last(
        &["convert"],
        &input,
        &["--page", "all", "--to", "png", "-o"],
        dir.path().join("out.png"),
    );
    assert_eq!(output.status.code(), Some(1));
    let stderr = stderr_of(&output);
    assert!(
        stderr.contains(
            "'all' for --page writes one file per frame/page, so it can't be combined with -o/--output."
        ),
        "{stderr}"
    );
    assert!(!stderr.contains("sheet"), "{stderr}");
}

#[test]
fn out_of_range_tiff_index_uses_zero_based_page_name() {
    let dir = tempfile::tempdir().unwrap();
    let tiff = multipage_tiff(dir.path(), "scan.tiff");
    let output = run_between(&["convert"], &tiff, &["--to", "png", "--page", "7"]);
    let stderr = stderr_of(&output);
    assert!(!output.status.success(), "{stderr}");
    assert!(
        stderr.contains(&format!(
            "Page index 7 is out of range — '{}' has 3 pages.",
            tiff.display()
        )),
        "{stderr}"
    );
}

#[test]
fn selected_inputs_survive_frame_fanout_conflicts() {
    for jobs in ["1", "4"] {
        let dir = tempfile::tempdir().unwrap();
        let input = animated_gif(dir.path(), "anim.gif");
        let victim = write_image(dir.path(), "anim-1.png", &flat(2, [0, 0, 255, 255]));
        let before = std::fs::read(&input).unwrap();
        let victim_before = std::fs::read(&victim).unwrap();
        let result = iqleb()
            .args([
                "convert", "--page", "all", "--to", "png", "--json", "--jobs", jobs,
            ])
            .args([&input, &victim])
            .output()
            .unwrap();
        assert_eq!(std::fs::read(&input).unwrap(), before);
        assert_eq!(std::fs::read(&victim).unwrap(), victim_before);
        assert!(!dir.path().join("anim-2.png").exists());
        assert!(!dir.path().join("anim-3.png").exists());
        assert!(!dir.path().join("anim-1-1.png").exists());
        assert!(!result.status.success());
        assert!(result.stdout.is_empty());
        assert!(stderr_of(&result).contains("would overwrite selected input"));
    }
}

#[test]
fn page_all_writes_one_file_per_frame() {
    let dir = tempfile::tempdir().unwrap();
    let input = animated_gif(dir.path(), "anim.gif");

    let output = run_between(&["convert"], &input, &["--to", "png", "--page", "all"]);
    assert!(output.status.success(), "stderr: {}", stderr_of(&output));

    for (n, channel) in [(1usize, 0usize), (2, 1), (3, 2)] {
        let path = dir.path().join(format!("anim-{n}.png"));
        assert!(path.exists(), "{} was not written", path.display());
        assert_eq!(
            brightest_channel(&path),
            channel,
            "anim-{n}.png holds the wrong frame"
        );
    }
    assert!(!dir.path().join("anim-0.png").exists());
    assert!(!dir.path().join("anim-4.png").exists());

    let stdout = stdout_of(&output);
    assert!(stdout.contains("3 frames converted"), "{stdout}");
}

fn assert_page_all_decodes_the_animation_once(stall: Duration) {
    use image::codecs::gif::GifEncoder;
    use std::io::Write;
    use std::process::Stdio;

    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("long.gif");
    let mut encoder = GifEncoder::new(std::fs::File::create(&input).unwrap());
    for shade in 0..120u8 {
        let (w, h, pixels) = flat(128, [shade, 255 - shade, shade / 2, 255]).to_rgba8();
        let buffer = image::RgbaImage::from_raw(w, h, pixels).unwrap();
        encoder.encode_frame(image::Frame::new(buffer)).unwrap();
    }
    drop(encoder);
    let last = iqleb_image::decode_frame(&input, 119).unwrap().to_rgba8();

    std::thread::sleep(stall);
    let mut child = iqleb()
        .arg("convert")
        .arg(&input)
        .args(["--to", "bmp", "--page", "all", "--jobs", "1"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn iqleb");
    let first = dir.path().join("long-1.bmp");
    while !first.exists() && child.try_wait().unwrap().is_none() {
        std::thread::sleep(Duration::from_millis(10));
    }
    std::fs::OpenOptions::new()
        .write(true)
        .open(&input)
        .unwrap()
        .write_all(b"NOTGIF")
        .unwrap();
    let output = child.wait_with_output().expect("wait for iqleb");

    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    assert_eq!(
        iqleb_image::decode_from_path(&dir.path().join("long-120.bmp"))
            .unwrap()
            .to_rgba8(),
        last
    );
}

#[test]
fn page_all_decodes_an_animation_once_rather_than_once_per_frame() {
    assert_page_all_decodes_the_animation_once(Duration::ZERO);
}

#[test]
fn page_all_decodes_an_animation_once_rather_than_once_per_frame_on_a_stalled_host() {
    assert_page_all_decodes_the_animation_once(Duration::from_secs(10));
}

#[test]
fn page_all_on_a_still_image_writes_one_file() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_image(dir.path(), "photo.png", &gradient(16, 16));

    let output = run_between(&["convert"], &input, &["--to", "jpg", "--page", "all"]);
    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    assert!(dir.path().join("photo-1.jpg").exists());
}

#[test]
fn the_fan_out_is_one_flag_across_both_families() {
    use rust_xlsxwriter::Workbook;

    let dir = tempfile::tempdir().unwrap();
    let gif = animated_gif(dir.path(), "anim.gif");

    let book = dir.path().join("book.xlsx");
    let mut workbook = Workbook::new();
    for (n, name) in ["First", "Second"].iter().enumerate() {
        let sheet = workbook.add_worksheet().set_name(*name).unwrap();
        sheet.write_string(0, 0, "id").unwrap();
        sheet.write_number(1, 0, n as f64).unwrap();
    }
    workbook.save(&book).unwrap();

    let output = iqleb()
        .args(["convert"])
        .arg(&gif)
        .arg(&book)
        .args(["--sheet", "all"])
        .output()
        .expect("run iqleb");
    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    for name in ["anim-1.png", "anim-2.png", "anim-3.png"] {
        assert!(dir.path().join(name).exists(), "{name} missing");
    }
    for name in ["book-First.parquet", "book-Second.parquet"] {
        assert!(dir.path().join(name).exists(), "{name} missing");
    }
}
