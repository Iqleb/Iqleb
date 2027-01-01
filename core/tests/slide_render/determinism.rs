use std::path::Path;
use std::process::Command;

use iqleb_core::rich_content::read_pptx;
use iqleb_core::slide_render::{layout, RenderLimits};
use iqleb_core::ConversionCancellation;

use super::support::sha256_hex;

const CHILD: &str = "SLIDE_RENDER_DETERMINISM_CHILD";
const TEST: &str =
    "slide_render::determinism::fresh_processes_write_identical_pdf_and_raster_bytes";
const DECKS: [&str; 4] = ["rtl-mixed", "fonts", "presets", "picture-transform"];

fn digest() -> String {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("deck-render")
        .join("decks");
    let mut all = String::new();
    for deck in DECKS {
        let presentation = read_pptx(&root.join(format!("{deck}.pptx")))
            .expect("reads")
            .presentation;
        let scene = layout(
            &presentation,
            &RenderLimits::default(),
            &ConversionCancellation::new(),
        )
        .expect("lays out");
        let pdf = scene
            .write_pdf(Vec::new(), &ConversionCancellation::new())
            .expect("PDF");
        let raster = scene
            .rasterise(0, 96.0, &ConversionCancellation::new())
            .expect("raster");
        all.push_str(&sha256_hex(&pdf));
        all.push_str(&sha256_hex(&raster.rgba));
    }
    sha256_hex(all.as_bytes())
}

#[test]
fn fresh_processes_write_identical_pdf_and_raster_bytes() {
    if std::env::var_os(CHILD).is_some() {
        println!("DIGEST={}", digest());
        return;
    }
    let own = digest();
    for _ in 0..3 {
        let output = Command::new(std::env::current_exe().expect("this test binary"))
            .args(["--exact", TEST, "--nocapture", "--test-threads=1"])
            .env_clear()
            .env(CHILD, "1")
            .output()
            .expect("run a fresh process");
        let stdout = String::from_utf8_lossy(&output.stdout);
        let line = stdout
            .lines()
            .find_map(|line| line.split_once("DIGEST=").map(|(_, digest)| digest.trim()))
            .unwrap_or_else(|| {
                panic!(
                    "no digest: {stdout} {}",
                    String::from_utf8_lossy(&output.stderr)
                )
            });
        assert_eq!(line, own);
    }
}
