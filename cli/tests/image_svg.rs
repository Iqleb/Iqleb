use crate::common;
use crate::formats_plain_text::format_entry;

use common::{iqleb, run_on_two, stderr_of, stdout_of};

const NS: &str = r#"xmlns="http://www.w3.org/2000/svg""#;

fn picture(dir: &std::path::Path, name: &str, body: &str) -> std::path::PathBuf {
    let path = dir.join(name);
    std::fs::write(
        &path,
        format!(r##"<svg {NS} width="12" height="8">{body}</svg>"##),
    )
    .unwrap();
    path
}

#[test]
fn svg_converts_to_png_and_names_its_beta_route() {
    let dir = tempfile::tempdir().unwrap();
    let input = picture(
        dir.path(),
        "logo.svg",
        r##"<rect width="6" height="8" fill="#336699"/>"##,
    );
    let out = dir.path().join("logo.png");
    let output = run_on_two(&["convert", "--to", "png", "--json", "-o"], &out, &input);
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert!(
        stderr_of(&output).contains(
            "beta route: svg to png runs normally but is still maturing; its limits are in docs/reference/beta-routes.md#svg-to-png"
        ),
        "{}",
        stderr_of(&output)
    );
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["results"][0]["maturity"], "beta");
    let image = image::open(&out).unwrap().to_rgba8();
    assert_eq!(image.dimensions(), (12, 8));
    assert_eq!(image.get_pixel(1, 1).0, [0x33, 0x66, 0x99, 255]);
    assert_eq!(image.get_pixel(9, 1).0, [0, 0, 0, 0]);
}

#[test]
fn svg_converts_to_pdf_and_names_its_beta_route() {
    let dir = tempfile::tempdir().unwrap();
    let input = picture(dir.path(), "logo.svg", r#"<rect width="12" height="8"/>"#);
    let out = dir.path().join("logo.pdf");
    let output = run_on_two(&["convert", "--to", "pdf", "-o"], &out, &input);
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert!(stderr_of(&output).contains("beta route: svg to pdf"));
    assert!(std::fs::read(&out).unwrap().starts_with(b"%PDF-"));
}

#[test]
fn svg_to_pdf_is_vector_by_default_and_a_picture_on_request() {
    let dir = tempfile::tempdir().unwrap();
    let input = picture(dir.path(), "logo.svg", r#"<rect width="12" height="8"/>"#);
    let fidelity = |extra: &[&str], name: &str| {
        let out = dir.path().join(name);
        let output = iqleb()
            .args(["convert", "--to", "pdf", "--json"])
            .args(extra)
            .arg("-o")
            .arg(&out)
            .arg(&input)
            .output()
            .unwrap();
        assert!(output.status.success(), "{}", stderr_of(&output));
        let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        let bytes = String::from_utf8_lossy(&std::fs::read(&out).unwrap()).into_owned();
        (
            report["results"][0]["document"]["fidelity"].clone(),
            bytes.contains("/Subtype /Form"),
            bytes.contains("/Subtype /Image"),
        )
    };
    assert_eq!(
        fidelity(&[], "default.pdf"),
        (serde_json::json!("vector-pages"), true, false)
    );
    assert_eq!(
        fidelity(&["--svg-pdf", "vector"], "vector.pdf"),
        (serde_json::json!("vector-pages"), true, false)
    );
    assert_eq!(
        fidelity(&["--svg-pdf", "IMAGE"], "image.pdf"),
        (serde_json::json!("image-pages"), false, true)
    );
}

#[test]
fn svg_pdf_is_refused_off_pdf_output_and_for_an_unknown_route() {
    let dir = tempfile::tempdir().unwrap();
    let input = picture(dir.path(), "logo.svg", r#"<rect width="12" height="8"/>"#);
    let off = iqleb()
        .args(["convert", "--to", "png", "--svg-pdf", "image", "-o"])
        .arg(dir.path().join("logo.png"))
        .arg(&input)
        .output()
        .unwrap();
    assert!(!off.status.success());
    assert!(
        stderr_of(&off).contains(
            "--svg-pdf only applies to PDF output; pass --to pdf, or -o with a .pdf name."
        ),
        "{}",
        stderr_of(&off)
    );
    let unknown = iqleb()
        .args(["convert", "--to", "pdf", "--svg-pdf", "paths", "-o"])
        .arg(dir.path().join("logo.pdf"))
        .arg(&input)
        .output()
        .unwrap();
    assert_eq!(unknown.status.code(), Some(2), "{}", stderr_of(&unknown));
    assert!(!dir.path().join("logo.png").exists());
    assert!(!dir.path().join("logo.pdf").exists());
}

#[test]
fn svg_offers_exactly_png_and_pdf_in_the_catalog() {
    let entry = format_entry("svg");
    assert_eq!(entry["inputOnly"], true);
    assert_eq!(entry["allowedOutputs"], serde_json::json!(["png", "pdf"]));
    assert_eq!(entry["maturity"], serde_json::json!(["beta", "beta"]));
}

#[test]
fn svg_to_another_raster_is_refused_without_writing() {
    let dir = tempfile::tempdir().unwrap();
    let input = picture(dir.path(), "logo.svg", r#"<rect width="12" height="8"/>"#);
    let out = dir.path().join("logo.jpg");
    let output = run_on_two(&["convert", "--to", "jpeg", "-o"], &out, &input);
    assert!(!output.status.success());
    assert!(!out.exists());
}

#[test]
fn text_is_refused_with_advice_and_leaves_no_output() {
    let dir = tempfile::tempdir().unwrap();
    let input = picture(dir.path(), "words.svg", "<text>hello</text>");
    let out = dir.path().join("words.png");
    let output = run_on_two(&["convert", "--to", "png", "-o"], &out, &input);
    assert!(!output.status.success());
    assert!(
        stderr_of(&output).contains("SVG text is not supported")
            && stderr_of(&output).contains("outlines")
            && !stderr_of(&output).contains("ship"),
        "{}",
        stderr_of(&output)
    );
    assert!(!out.exists());
}

#[test]
fn dropped_features_are_reported_and_fail_on_loss_refuses_them() {
    let dir = tempfile::tempdir().unwrap();
    let input = picture(
        dir.path(),
        "live.svg",
        r#"<script>run()</script><rect width="12" height="8"/>"#,
    );
    let out = dir.path().join("live.png");
    let output = run_on_two(&["convert", "--to", "png", "-o"], &out, &input);
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert!(
        stderr_of(&output).contains("scripts and event handlers"),
        "{}",
        stderr_of(&output)
    );
    let strict = dir.path().join("strict.png");
    let output = run_on_two(
        &["convert", "--to", "png", "--fail-on-loss", "-o"],
        &strict,
        &input,
    );
    assert!(!output.status.success());
    assert!(!strict.exists());
}

#[test]
fn inspect_reports_the_rendered_size() {
    let dir = tempfile::tempdir().unwrap();
    let input = picture(dir.path(), "logo.svg", r#"<rect width="12" height="8"/>"#);
    let output = iqleb().arg("inspect").arg(&input).output().unwrap();
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert!(stdout_of(&output).contains("12"), "{}", stdout_of(&output));
}

fn dpi_of(path: &std::path::Path) -> f64 {
    let bytes = std::fs::read(path).unwrap();
    let at = bytes.windows(4).position(|w| w == b"pHYs").unwrap() + 4;
    f64::from(u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap())) * 0.0254
}

fn convert_sized(
    dir: &std::path::Path,
    to: &str,
    size: &str,
) -> (std::process::Output, std::path::PathBuf) {
    convert_sized_by(dir, to, size, &[])
}

fn convert_sized_by(
    dir: &std::path::Path,
    to: &str,
    size: &str,
    extra: &[&str],
) -> (std::process::Output, std::path::PathBuf) {
    let input = picture(
        dir,
        "logo.svg",
        r##"<rect width="6" height="8" fill="#336699"/>"##,
    );
    let out = dir.join(format!("logo-{size}-{}.{to}", extra.len()));
    let output = iqleb()
        .args(["convert", "--overwrite", "--to", to, "--svg-size", size])
        .args(extra)
        .arg("-o")
        .arg(&out)
        .arg(&input)
        .output()
        .unwrap();
    (output, out)
}

#[test]
fn svg_size_scales_the_png_and_records_the_dpi() {
    let dir = tempfile::tempdir().unwrap();
    let (output, out) = convert_sized(dir.path(), "png", "2x");
    assert!(output.status.success(), "{}", stderr_of(&output));
    let image = image::open(&out).unwrap().to_rgba8();
    assert_eq!(image.dimensions(), (24, 16));
    assert_eq!(image.get_pixel(11, 1).0, [0x33, 0x66, 0x99, 255]);
    assert_eq!(image.get_pixel(12, 1).0, [0, 0, 0, 0]);
    assert_eq!(dpi_of(&out).round(), 192.0);
}

#[test]
fn svg_size_accepts_a_target_width_and_height() {
    let dir = tempfile::tempdir().unwrap();
    let (output, out) = convert_sized(dir.path(), "png", "36w");
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert_eq!(image::open(&out).unwrap().to_rgba8().dimensions(), (36, 24));
    let (output, out) = convert_sized(dir.path(), "png", "40h");
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert_eq!(image::open(&out).unwrap().to_rgba8().dimensions(), (60, 40));
}

#[test]
fn svg_size_keeps_the_pdf_page_size() {
    let dir = tempfile::tempdir().unwrap();
    let (output, out) = convert_sized_by(dir.path(), "pdf", "2x", &["--svg-pdf", "image"]);
    assert!(output.status.success(), "{}", stderr_of(&output));
    let text = String::from_utf8_lossy(&std::fs::read(&out).unwrap()).into_owned();
    assert!(text.contains("/MediaBox [0 0 9 6]"), "{text}");
    assert!(text.contains("/Width 24"), "{text}");
    let (output, out) = convert_sized(dir.path(), "pdf", "3x");
    assert!(output.status.success(), "{}", stderr_of(&output));
    let text = String::from_utf8_lossy(&std::fs::read(&out).unwrap()).into_owned();
    assert!(text.contains("/MediaBox [0 0 9 6]"), "{text}");
    assert!(!text.contains("/Subtype /Image"), "{text}");
}

#[test]
fn svg_size_is_deterministic() {
    let dir = tempfile::tempdir().unwrap();
    let (_, first) = convert_sized(dir.path(), "png", "3x");
    let kept = std::fs::read(&first).unwrap();
    let (_, second) = convert_sized(dir.path(), "png", "3x");
    assert_eq!(kept, std::fs::read(&second).unwrap());
}

#[test]
fn svg_size_values_outside_the_ranges_are_refused_before_anything_is_written() {
    let dir = tempfile::tempdir().unwrap();
    for size in ["0x", "65x", "0.1x", "abc", "0w", "40000w", "2"] {
        let (output, out) = convert_sized(dir.path(), "png", size);
        assert!(!output.status.success(), "{size}");
        assert!(
            stderr_of(&output).contains("--svg-size"),
            "{size}: {}",
            stderr_of(&output)
        );
        assert!(!out.exists(), "{size}");
    }
}

#[test]
fn svg_size_that_would_exceed_the_picture_limits_names_the_memory_limit() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("big.svg");
    std::fs::write(&input, format!(r#"<svg {NS} width="8192" height="8192"/>"#)).unwrap();
    let out = dir.path().join("big.png");
    let output = run_on_two(
        &["convert", "--to", "png", "--svg-size", "4x", "-o"],
        &out,
        &input,
    );
    assert!(!output.status.success());
    assert!(
        stderr_of(&output).contains("needs more memory"),
        "{}",
        stderr_of(&output)
    );
    assert!(!out.exists());
}

#[test]
fn svg_size_is_refused_for_every_other_input() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("pixel.png");
    image::RgbaImage::new(2, 2).save(&input).unwrap();
    let out = dir.path().join("pixel.jpg");
    let output = run_on_two(
        &["convert", "--to", "jpeg", "--svg-size", "2x", "-o"],
        &out,
        &input,
    );
    assert!(!output.status.success());
    assert!(
        stderr_of(&output).contains("applies only to SVG input"),
        "{}",
        stderr_of(&output)
    );
    assert!(!out.exists());
}
