use super::images_support::{multipage_tiff, tiff_fixtures};
use crate::common::{
    inspect_json, run_between, run_on, run_on_last, stderr_of, stdout_of, write_file,
};
use std::path::Path;

#[test]
fn tiff_page_selection_and_inspection_use_the_existing_page_surface() {
    let dir = tempfile::tempdir().unwrap();
    let input = multipage_tiff(dir.path(), "scan.tiff");

    let json = inspect_json(&input);
    assert_eq!(json["image"]["frames"], 3);

    let output_path = dir.path().join("page-2.png");
    let output = run_on_last(
        &["convert"],
        &input,
        &["--to", "png", "--page", "1", "-o"],
        &output_path,
    );
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert_eq!(
        iqleb_image::decode_from_path(&output_path)
            .unwrap()
            .to_rgba8(),
        tiff_fixtures::expected_page(1)
    );
}

#[test]
fn inspect_sheet_reports_the_selected_frame() {
    let dir = tempfile::tempdir().unwrap();
    let sized = multipage_tiff(dir.path(), "scan.tiff");
    let typed = write_file(dir.path(), "types.tiff", tiff_fixtures::variant_pages());

    let inspect = |input: &Path, frame: &str| {
        let output = run_on(&["inspect", "--json", "--sheet", frame], input);
        assert!(output.status.success(), "{}", stderr_of(&output));
        serde_json::from_slice::<serde_json::Value>(&output.stdout).unwrap()
    };

    let page_one = inspect(&sized, "1");
    assert_eq!(page_one["image"]["width"], 3);
    assert_eq!(page_one["image"]["height"], 2);
    assert_eq!(page_one["image"]["frames"], 3);
    assert_eq!(page_one["inspectedSheet"], "1");
    let page_two = inspect(&sized, "2");
    assert_eq!(page_two["image"]["width"], 1);
    assert_eq!(page_two["image"]["height"], 2);

    assert_eq!(inspect(&typed, "0")["image"]["colorType"], "RGB8");
    assert_eq!(inspect(&typed, "1")["image"]["colorType"], "L8");

    let text = run_on(&["inspect", "--sheet", "1"], &sized);
    let text = stdout_of(&text);
    assert!(text.contains("size:    3×2"), "{text}");
    assert!(text.contains("frame:   1"), "{text}");

    let without = inspect_json(&sized);
    assert_eq!(without["image"]["width"], 2);
    assert!(without["inspectedSheet"].is_null());

    let refused = run_on(&["inspect", "--sheet", "3"], &sized);
    assert!(!refused.status.success());
    assert!(stderr_of(&refused).contains("out of range"));
}

#[test]
fn page_all_fans_a_multipage_tiff_out_with_one_based_names() {
    let dir = tempfile::tempdir().unwrap();
    let input = multipage_tiff(dir.path(), "scan.tiff");

    let output = run_between(&["convert"], &input, &["--to", "png", "--page", "all"]);
    assert!(output.status.success(), "{}", stderr_of(&output));
    for index in 0..3 {
        let path = dir.path().join(format!("scan-{}.png", index + 1));
        assert!(path.exists(), "{} missing", path.display());
        assert_eq!(
            iqleb_image::decode_from_path(&path).unwrap().to_rgba8(),
            tiff_fixtures::expected_page(index),
            "{} decoded the wrong TIFF page",
            path.display()
        );
    }
    assert!(!dir.path().join("scan-0.png").exists());
    assert!(!dir.path().join("scan-4.png").exists());
    assert!(
        stdout_of(&output).contains("3 frames converted"),
        "{}",
        stdout_of(&output)
    );
}

#[test]
fn page_all_rejects_oversized_later_tiff_pages_before_fan_out() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "oversized.tiff",
        tiff_fixtures::oversized_later_page_tiff(),
    );
    let output = run_between(&["convert"], &input, &["--to", "png", "--page", "all"]);
    assert!(!output.status.success(), "oversized unexpectedly converted");
    assert!(!dir.path().join("oversized-1.png").exists());
}

#[test]
fn page_all_writes_the_pages_before_a_broken_tiff_page_chain_and_reports_the_damaged_page_once() {
    let dir = tempfile::tempdir().unwrap();
    for (name, bytes, written, succeeds) in [
        (
            "truncated",
            tiff_fixtures::truncated_later_ifd_tiff(),
            1,
            false,
        ),
        ("cycle", tiff_fixtures::cyclic_ifd_tiff(), 2, true),
        ("outside", tiff_fixtures::out_of_file_ifd_tiff(), 1, true),
    ] {
        let input = write_file(dir.path(), &format!("{name}.tiff"), bytes);
        let output = run_between(&["convert"], &input, &["--to", "png", "--page", "all"]);
        let stderr = stderr_of(&output);
        assert_eq!(output.status.success(), succeeds, "{name}: {stderr}");
        for page in 1..=2 {
            let file = dir.path().join(format!("{name}-{page}.png"));
            assert_eq!(file.exists(), page <= written, "{name} page {page}");
        }
        let damaged = stderr
            .matches("page 2 uses a TIFF variant Iqleb can't read")
            .count();
        assert_eq!(damaged, usize::from(!succeeds), "{name}: {stderr}");
    }
}

#[test]
fn page_all_writes_the_decodable_tiff_pages_and_names_the_unsupported_ones() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "variants.tiff", tiff_fixtures::variant_pages());
    let pages = tiff_fixtures::VARIANT_PAGES;

    let output = run_between(&["convert"], &input, &["--to", "png", "--page", "all"]);
    let stderr = stderr_of(&output);
    assert!(!output.status.success(), "{stderr}");
    assert!(!stderr.contains("isn't valid"), "{stderr}");
    let refused = (0..pages)
        .filter(|index| tiff_fixtures::expected_variant(*index).is_err())
        .count();
    assert!(
        stderr.contains(&format!("{refused} of {pages} conversions failed")),
        "{stderr}"
    );
    for index in 0..pages {
        let path = dir.path().join(format!("variants-{}.png", index + 1));
        match tiff_fixtures::expected_variant(index) {
            Ok(expected) => assert_eq!(
                iqleb_image::decode_from_path(&path).unwrap().to_rgba8(),
                expected,
                "{}",
                path.display()
            ),
            Err(named) => {
                assert!(!path.exists(), "{}", path.display());
                let refusal = format!(
                    "page {} uses a TIFF variant Iqleb can't read ({named})",
                    index + 1
                );
                assert!(stderr.contains(&refusal), "{stderr}");
            }
        }
    }
}

#[test]
fn a_tiff_with_unsupported_pages_inspects_and_converts_its_first_page() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "variants.tiff", tiff_fixtures::variant_pages());
    let pages = tiff_fixtures::VARIANT_PAGES;

    let json = inspect_json(&input);
    assert_eq!(json["image"]["frames"], pages);

    let first = dir.path().join("first.png");
    let converted = run_on_last(&["convert"], &input, &["--to", "png", "-o"], &first);
    assert!(converted.status.success(), "{}", stderr_of(&converted));
    assert!(
        stderr_of(&converted).contains(&format!("{pages} frames")),
        "{}",
        stderr_of(&converted)
    );
    assert_eq!(
        iqleb_image::decode_from_path(&first).unwrap().to_rgba8(),
        tiff_fixtures::expected_variant(0).unwrap()
    );

    let palette = write_file(dir.path(), "palette.tiff", tiff_fixtures::variant_page(2));
    let converted_palette = dir.path().join("palette.png");
    let converted = run_on_last(
        &["convert"],
        &palette,
        &["--to", "png", "-o"],
        &converted_palette,
    );
    assert!(converted.status.success(), "{}", stderr_of(&converted));
    assert_eq!(
        iqleb_image::decode_from_path(&converted_palette)
            .unwrap()
            .to_rgba8(),
        tiff_fixtures::expected_variant(2).unwrap()
    );
}
