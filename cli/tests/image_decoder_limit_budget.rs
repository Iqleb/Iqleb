use crate::common::{iqleb, stderr_of, write_file};
use crate::image_other_decoder_limits::{convert_to, inspect};

fn canvas_with_one_pixel_frame(side: u16) -> Vec<u8> {
    let mut out = b"GIF89a".to_vec();
    out.extend(side.to_le_bytes());
    out.extend(side.to_le_bytes());
    out.extend([0x80, 0, 0, 0, 0, 0, 255, 255, 255]);
    out.extend([0x2C, 0, 0, 0, 0, 1, 0, 1, 0, 0]);
    out.extend([0x02, 0x02, 0x44, 0x01, 0x00, 0x3B]);
    out
}

#[test]
fn the_decoder_limit_of_a_gif_follows_the_memory_budget_variable() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_file(dir.path(), "wide.gif", canvas_with_one_pixel_frame(8200));
    let refused = convert_to(&path, "1536", "png");
    let message = stderr_of(&refused);
    assert!(!refused.status.success(), "{message}");
    assert!(
        message.contains(
            "decoding it needs 513.0 MiB of working memory, above the 512.0 MiB limit; \
             IQLEB_MEMORY_BUDGET_MB=1540 or more would allow it"
        ),
        "{message}"
    );
    let allowed = convert_to(&path, "1540", "png");
    assert!(allowed.status.success(), "{}", stderr_of(&allowed));
    assert!(path.with_extension("png").is_file());
}

#[test]
fn the_limit_rises_to_a_third_of_the_budget_and_stops_at_one_gibibyte() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_file(dir.path(), "huge.gif", canvas_with_one_pixel_frame(12_000));
    for (budget, limit) in [("1536", "512.0"), ("3000", "1000.0"), ("9000", "1024.0")] {
        let refused = convert_to(&path, budget, "png");
        let message = stderr_of(&refused);
        assert!(!refused.status.success(), "{message}");
        assert!(
            message.contains(&format!(
                "decoding it needs 1098.6 MiB of working memory, above the {limit} MiB limit; \
                 no setting raises it above 1.0 GiB, so only a smaller image fits"
            )),
            "{budget}: {message}"
        );
    }
}

#[test]
fn inspect_reports_a_gif_the_decoder_limit_refuses() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_file(dir.path(), "huge.gif", canvas_with_one_pixel_frame(12_000));
    let inspected = inspect(&path, "1536");
    assert!(inspected.status.success(), "{}", stderr_of(&inspected));
    let text = String::from_utf8_lossy(&inspected.stdout);
    assert!(text.contains("format:  GIF"), "{text}");
    assert!(text.contains("size:    12000×12000"), "{text}");
    assert!(text.contains("color:   RGBA8"), "{text}");
}

fn two_frames_on_a_canvas(side: u16) -> Vec<u8> {
    let mut out = canvas_with_one_pixel_frame(side);
    let trailer = out.pop();
    assert_eq!(trailer, Some(0x3B));
    out.extend([0x2C, 0, 0, 0, 0, 1, 0, 1, 0, 0]);
    out.extend([0x02, 0x02, 0x44, 0x01, 0x00, 0x3B]);
    out
}

#[test]
fn a_gif_converted_to_pdf_uses_the_budget_limit() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_file(dir.path(), "wide.gif", canvas_with_one_pixel_frame(8200));
    assert!(!convert_to(&path, "1536", "pdf").status.success());
    let allowed = convert_to(&path, "3000", "pdf");
    assert!(allowed.status.success(), "{}", stderr_of(&allowed));
}

#[test]
fn inspecting_a_later_frame_uses_the_budget_limit() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_file(dir.path(), "wide.gif", two_frames_on_a_canvas(8200));
    let inspect = |budget: &str| {
        iqleb()
            .env("IQLEB_MEMORY_BUDGET_MB", budget)
            .args(["inspect", "--sheet", "1"])
            .arg(&path)
            .output()
            .unwrap()
    };
    assert!(!inspect("1536").status.success());
    let allowed = inspect("3000");
    assert!(allowed.status.success(), "{}", stderr_of(&allowed));
}
