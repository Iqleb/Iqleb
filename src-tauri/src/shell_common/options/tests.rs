use super::*;
use crate::commands::options::DialectArgs;

const WINDOW_RULE: &str = include_str!("../../../../src/columnTypes.ts");

fn window_text_targets() -> Vec<OutputFormat> {
    let list = WINDOW_RULE
        .split("TEXT_TARGETS: readonly string[] = [")
        .nth(1)
        .and_then(|rest| rest.split(']').next())
        .unwrap();
    list.split(',')
        .map(|name| OutputFormat::from_token(name.trim().trim_matches('"')).unwrap())
        .collect()
}

fn right_click(contents: &str, to: OutputFormat) -> String {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("prices.csv");
    let output = dir.path().join("prices.out");
    std::fs::write(&input, contents).unwrap();
    iqleb_core::convert(&input, &output, &shell_convert_options(to), |_| {}).unwrap();
    std::fs::read_to_string(output).unwrap()
}

#[test]
fn the_context_menu_strips_image_metadata_like_the_window_does() {
    let options = shell_convert_options(OutputFormat::Png);
    assert!(
        options.image.strip_metadata(),
        "the context menu would preserve EXIF the window strips"
    );
    assert_eq!(options.image.quality(), iqleb_core::DEFAULT_IMAGE_QUALITY);
    assert!(
        !options.image.lossless(),
        "demanding lossless would refuse JPEG and GIF outright"
    );
}

#[test]
fn the_context_menu_reads_columns_as_text_for_the_targets_the_window_does() {
    let text = window_text_targets();
    assert_eq!(text.len(), 4);
    for to in OutputFormat::ALL.iter().copied() {
        let window: DialectArgs =
            serde_json::from_value(serde_json::json!({ "allStrings": text.contains(&to) }))
                .unwrap();
        assert_eq!(
            shell_convert_options(to).csv,
            window.into_options().unwrap(),
            "{to:?}"
        );
    }
}

#[test]
fn a_context_menu_conversion_to_delimited_text_keeps_values_as_written() {
    assert_eq!(
        right_click("price,code,day\n129.00,1e3,2024-1-5\n", OutputFormat::Tsv),
        "price\tcode\tday\n129.00\t1e3\t2024-1-5\n"
    );
}

#[test]
fn a_context_menu_conversion_to_a_typed_target_still_detects_types() {
    let written = right_click("price,code\n129.00,1e3\n", OutputFormat::Jsonl);
    assert_eq!(written, "{\"price\":129.0,\"code\":1000.0}\n");
}
