use super::*;

#[test]
fn ts_gets_no_file_manager_entry_and_the_other_transport_streams_keep_theirs() {
    assert_eq!(mime_type("ts"), None);
    let patterns: Vec<String> = offered_targets()
        .into_iter()
        .flat_map(thunar_actions)
        .flat_map(|action| thunar_patterns(&action))
        .collect();
    for target in offered_targets() {
        assert!(!extensions_offering(target).contains(&"ts"));
    }
    assert!(!patterns
        .iter()
        .any(|pattern| pattern.eq_ignore_ascii_case("*.ts")));
    for ext in ["mts", "m2ts", "mpg", "mpeg", "vob"] {
        assert!(
            extensions_offering(OutputFormat::Mp4).contains(&ext),
            ".{ext}"
        );
        assert!(patterns.contains(&format!("*.{ext}")), ".{ext}");
    }
}
