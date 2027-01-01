mod support {
    pub mod flat_bmp;
    pub mod flat_jpeg;
    pub mod flat_webp;
    pub mod limit_message;
    pub mod zero_png;
}

use iqleb_image::{decode_from_path, inspect_summary, set_memory_budget_source, ColorType};
use support::flat_bmp::write_flat_bmp;
use support::flat_jpeg::flat_jpeg;
use support::flat_webp::{flat_lossless, riff};
use support::limit_message::limit_message;
use support::zero_png::zero_png;

#[test]
fn a_refusal_names_the_charge_and_the_limit_and_inspect_still_reports_the_image() {
    set_memory_budget_source(|| 600 * 1024 * 1024);
    let dir = tempfile::tempdir().unwrap();
    let file = |name: &str, bytes: Vec<u8>| std::fs::write(dir.path().join(name), bytes).unwrap();
    file("big.png", zero_png(9000, 9000, 16, 6));
    file("big.jpg", flat_jpeg(14_000, 14_000));
    file("big.webp", riff(&flat_lossless(16_383, 9000, [0; 4])));
    write_flat_bmp(&dir.path().join("big.bmp"), 14_000, 14_000, 24);
    for (name, size, colour, needed, megabytes) in [
        ("big.png", (9000, 9000), ColorType::Rgba16, "947.6", 2843),
        ("big.jpg", (14_000, 14_000), ColorType::Rgb8, "729.0", 2187),
        ("big.webp", (16_383, 9000), ColorType::Rgba8, "731.2", 2194),
        ("big.bmp", (14_000, 14_000), ColorType::Rgb8, "672.9", 2019),
    ] {
        let path = dir.path().join(name);
        let (max_alloc, message) = limit_message(decode_from_path(&path).unwrap_err());
        assert_eq!(max_alloc, "200.0 MiB");
        assert_eq!(
            message,
            format!(
                "decoding it needs {needed} MiB of working memory, above the 200.0 MiB limit; \
                 IQLEB_MEMORY_BUDGET_MB={megabytes} or more would allow it"
            )
        );
        let summary = inspect_summary(&path, None).unwrap();
        assert_eq!((summary.width, summary.height), size, "{name}");
        assert_eq!(summary.color_type, colour, "{name}");
    }
    file("huge.png", zero_png(13_000, 13_000, 16, 6));
    let (max_alloc, message) =
        limit_message(decode_from_path(&dir.path().join("huge.png")).unwrap_err());
    assert_eq!(max_alloc, "200.0 MiB");
    assert_eq!(
        message,
        "decoding it needs 1977.0 MiB of working memory, above the 200.0 MiB limit; \
         no setting raises it above 1.0 GiB, so only a smaller image fits"
    );
}
