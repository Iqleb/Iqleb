#[path = "../../iqleb-image/tests/support/zero_png.rs"]
pub(crate) mod zero_png;

use crate::common::{iqleb, write_file};
use std::path::Path;

fn convert_json(
    input: &Path,
    to: &str,
    output: &Path,
    budget_mb: Option<&str>,
) -> (Option<i32>, serde_json::Value) {
    let mut cmd = iqleb();
    if let Some(mb) = budget_mb {
        cmd.env("IQLEB_MEMORY_BUDGET_MB", mb);
    }
    let result = cmd
        .args(["convert", "--json", "--overwrite", "--to", to, "-o"])
        .arg(output)
        .arg(input)
        .output()
        .unwrap();
    let summary: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    (result.status.code(), summary["results"][0].clone())
}

#[test]
fn a_canvas_past_the_gif_encode_ceiling_is_refused_like_any_needs_more_memory_error() {
    let dir = tempfile::tempdir().unwrap();
    let canvas = write_file(
        dir.path(),
        "canvas.png",
        zero_png::zero_png(8192, 8448, 8, 2),
    );
    let wide = write_file(dir.path(), "wide.png", zero_png::zero_png(40_000, 1, 8, 0));
    let output = dir.path().join("canvas.gif");
    let (reference_code, reference) =
        convert_json(&wide, "gif", &dir.path().join("wide.gif"), None);
    assert_eq!(reference["errorKind"], "needs-memory");
    let (code, entry) = convert_json(&canvas, "gif", &output, None);
    assert_eq!(entry["errorKind"], "needs-memory", "{entry}");
    assert_eq!(entry["errorFields"]["detailTag"], "image-decoder-limits");
    assert_eq!(entry["errorFields"]["maxAlloc"], "512.0 MiB");
    assert_eq!(code, reference_code);
    assert!(entry["error"].as_str().unwrap().contains("canvas.png"));
    assert!(!output.exists());
    let leftovers: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().contains("iqleb"))
        .collect();
    assert!(leftovers.is_empty(), "{leftovers:?}");
}

#[test]
fn the_same_canvas_converts_to_png() {
    let dir = tempfile::tempdir().unwrap();
    let canvas = write_file(
        dir.path(),
        "canvas.png",
        zero_png::zero_png(8192, 8448, 8, 2),
    );
    let output = dir.path().join("again.png");
    let (code, entry) = convert_json(&canvas, "png", &output, Some("2048"));
    assert_eq!(code, Some(0), "{entry}");
    assert!(output.exists());
}
