use iqleb_core::{convert, ConvertOptions, OutputFormat, SheetSelector};

use super::tiff_walk_fixtures::{heavy_tiff, HEAVY_PAGES};

#[test]
fn a_refused_walk_refuses_every_remaining_page() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("pages.tif");
    std::fs::write(&input, heavy_tiff()).unwrap();
    let items: Vec<usize> = (0..HEAVY_PAGES).collect();
    for jobs in [1, 4] {
        let results = iqleb_core::map_frames(
            &items,
            jobs,
            |_| Some(input.as_path()),
            |&index| {
                let output = dir.path().join(format!("{jobs}-{index}.png"));
                let options = ConvertOptions {
                    to: OutputFormat::Png,
                    sheet: Some(SheetSelector::Index(index)),
                    ..Default::default()
                };
                let converted = convert(&input, &output, &options, |_| {}).is_ok();
                assert_eq!(output.exists(), converted);
                converted
            },
        );
        let read = results.iter().take_while(|ok| **ok).count();
        assert!(read > 0 && read < HEAVY_PAGES, "jobs {jobs}: {read}");
        assert!(!results[read..].contains(&true), "jobs {jobs}: {results:?}");
    }
}

#[test]
fn a_refused_walk_writes_no_pdf() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("pages.tif");
    std::fs::write(&input, heavy_tiff()).unwrap();
    let output = dir.path().join("pages.pdf");
    let options = ConvertOptions {
        to: OutputFormat::Pdf,
        ..Default::default()
    };
    let error = convert(&input, &output, &options, |_| {}).unwrap_err();
    assert!(error.to_string().contains("far more"), "{error}");
    assert!(!output.exists());
}
