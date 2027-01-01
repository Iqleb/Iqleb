use super::*;

#[test]
fn the_step_is_skipped_unless_the_diff_touches_the_writers_it_checks() {
    let reason = |path: &str| diff_skip_reason("independent-readers", &Ok(vec![path.to_string()]));
    for path in [
        "core/src/rich_content/odt_write/body.rs",
        "core/tests/independent_readers/lists.rs",
        "core/tests/common/outside_tool.rs",
        "core/tests/image_pdf/jpeg_colour.rs",
        "xtask/src/independent_readers.rs",
        "iqleb-image/src/pdf_embed.rs",
        "core/src/image_pdf.rs",
        "core/src/image_pdf/layout.rs",
        "core/tests/image_pdf/support/images.rs",
        "iqleb-image/src/jpeg_colour.rs",
        "iqleb-image/src/jpeg_segments.rs",
    ] {
        assert_eq!(reason(path), None, "{path}");
    }
    for path in [
        "core/src/read/mod.rs",
        "docs/engineering/README.md",
        "iqleb-image/src/lib.rs",
        "core/src/image_pdf_other.rs",
        "core/tests/image_pdf/pages.rs",
    ] {
        assert!(reason(path).is_some(), "{path}");
    }
}
