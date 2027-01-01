use iqleb_core::{convert, inspect, ConvertOptions, OutputFormat};

const CASES: [(&str, &str, &str); 5] = [
    ("cab/stored.cab", "a.zip", "cab"),
    ("cab/stored.cab", "a.tar.gz", "cab"),
    ("cab/stored.cab", "a.iso", "cab"),
    ("iso/plain.iso", "b.tar", "iso"),
    ("iso/plain.iso", "b.7z", "iso"),
];

#[test]
fn a_cabinet_or_disk_image_under_another_archive_name_is_refused_by_name() {
    let dir = tempfile::tempdir().unwrap();
    for (fixture, name, extension) in CASES {
        let input = dir.path().join(name);
        let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(fixture);
        std::fs::copy(source, &input).unwrap();
        let output = dir.path().join("out.zip");
        let options = ConvertOptions {
            to: if name.ends_with(".zip") {
                OutputFormat::SevenZ
            } else {
                OutputFormat::Zip
            },
            ..ConvertOptions::default()
        };
        let converted = convert(&input, &output, &options, |_| {}).unwrap_err();
        let inspected = inspect(&input, None).unwrap_err();
        for error in [converted, inspected] {
            let message = error.to_string();
            let advice = format!("rename it to .{extension}");
            assert!(message.contains(&advice), "{name}: {message}");
        }
        assert!(!output.exists());
    }
}
