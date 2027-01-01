use super::*;

#[test]
fn no_linux_action_converts_to_microdvd() {
    let tmp = tempfile::tempdir().unwrap();
    write_all(tmp.path()).unwrap();

    for sub in ["nautilus", "kde", "xfce"] {
        for entry in std::fs::read_dir(tmp.path().join(sub)).unwrap() {
            let path = entry.unwrap().path();
            let contents = std::fs::read_to_string(&path).unwrap();
            assert!(
                !contents.contains("--to microdvd"),
                "{} converts to MicroDVD",
                path.display()
            );
        }
    }
}

#[test]
fn microdvd_input_still_offers_the_other_subtitle_targets() {
    assert!(extensions_offering(OutputFormat::Srt).contains(&"sub"));
    assert_eq!(mime_type("sub"), Some("text/x-microdvd"));
}
