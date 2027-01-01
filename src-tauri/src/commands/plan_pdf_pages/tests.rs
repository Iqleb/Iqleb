use std::path::Path;

use serde_json::json;

use super::*;

fn args(json: &str) -> Option<PdfArgs> {
    Some(serde_json::from_str(json).unwrap())
}

fn planned(
    input: &Path,
    pdf: Option<PdfArgs>,
    sheet: Option<&str>,
) -> Result<PdfPagePlan, AppError> {
    tauri::async_runtime::block_on(plan_pdf_pages(
        input.display().to_string(),
        pdf,
        sheet.map(str::to_string),
    ))
}

const IMAGE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/icons/32x32.png");

fn picture(dir: &Path) -> std::path::PathBuf {
    let path = dir.join("icon.png");
    std::fs::copy(IMAGE, &path).unwrap();
    path
}

#[test]
fn a_picture_is_planned_in_the_shape_the_webview_reads() {
    let dir = tempfile::tempdir().unwrap();
    let input = picture(dir.path());
    let plan = planned(&input, args(r#"{"pageSize":"a4","marginMm":10}"#), None).unwrap();
    let placed = plan.pages[0];
    assert_eq!(
        serde_json::to_value(&plan).unwrap(),
        json!({
            "pages": [{
                "frame": 0,
                "sourceWidthPx": 32,
                "sourceHeightPx": 32,
                "pageWidthPt": placed.page_width_pt,
                "pageHeightPt": placed.page_height_pt,
                "imageXPt": placed.image_x_pt,
                "imageYPt": placed.image_y_pt,
                "imageWidthPt": placed.image_width_pt,
                "imageHeightPt": placed.image_height_pt,
                "marginPt": placed.margin_pt,
                "scale": placed.scale,
            }],
            "totalPages": 1,
        })
    );
    assert!((placed.page_width_pt - 595.2756).abs() < 0.01);
    assert!((placed.page_height_pt - 841.8898).abs() < 0.01);
    assert!((placed.margin_pt - 28.3465).abs() < 0.01);
    let engine = iqleb_core::PdfPageOptions::new(iqleb_core::PdfPageSize::A4, 10).unwrap();
    assert_eq!(
        plan,
        iqleb_core::plan_pdf_pages(&input, engine, None).unwrap()
    );
}

#[test]
fn absent_page_settings_are_the_engines_defaults() {
    let dir = tempfile::tempdir().unwrap();
    let input = picture(dir.path());
    assert_eq!(
        planned(&input, None, None).unwrap(),
        iqleb_core::plan_pdf_pages(&input, iqleb_core::PdfPageOptions::default(), None).unwrap()
    );
}

#[test]
fn the_all_frames_switch_and_a_named_page_reach_the_engine() {
    let dir = tempfile::tempdir().unwrap();
    let input = picture(dir.path());
    let every = planned(&input, args(r#"{"allFrames":true}"#), None).unwrap();
    assert_eq!(every.total_pages, 1);
    let first = planned(&input, None, Some("0")).unwrap();
    assert_eq!(first.pages[0].frame, 0);
    let error = planned(&input, None, Some("2")).unwrap_err();
    assert_eq!(error.kind, "frame-index-out-of-range");
    let error = planned(&input, None, Some("cover")).unwrap_err();
    assert_eq!(error.kind, "invalid-page-selector");
}

#[test]
fn an_input_that_is_no_picture_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let table = dir.path().join("table.csv");
    std::fs::write(&table, "a,b\n1,2\n").unwrap();
    assert_eq!(
        planned(&table, None, None).unwrap_err().kind,
        "unsupported-conversion"
    );
    assert_eq!(
        planned(&dir.path().join("never-opened.csv"), None, None)
            .unwrap_err()
            .kind,
        "unsupported-conversion"
    );
}

#[test]
fn a_folder_and_a_path_that_was_never_opened_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(
        planned(dir.path(), None, None).unwrap_err().kind,
        "input-is-folder"
    );
    let folder = dir.path().join("folder.png");
    std::fs::create_dir(&folder).unwrap();
    assert_eq!(
        planned(&folder, None, None).unwrap_err().kind,
        "input-is-folder"
    );
    assert!(planned(&dir.path().join("never-opened.png"), None, None).is_err());
}

#[test]
fn page_settings_outside_the_engines_range_are_refused_before_the_file_is_read() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("never-opened.png");
    let margin = planned(&missing, args(r#"{"marginMm":51}"#), None).unwrap_err();
    assert_eq!(margin.kind, "internal");
    let size = planned(&missing, args(r#"{"pageSize":"tabloid"}"#), None).unwrap_err();
    assert_eq!(size.kind, "internal");
}
