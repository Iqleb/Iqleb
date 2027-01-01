use iqleb_core::{convert, inspect, ConvertOptions, OutputFormat};

const FILES: [(&str, &str, &[u8], &str); 4] = [
    (
        "avi.mp4",
        "AVI",
        b"RIFF\x24\x00\x00\x00AVI LIST",
        "no qualifying demuxer exists",
    ),
    (
        "asf.mkv",
        "ASF or WMV",
        b"\x30\x26\xB2\x75\x8E\x66\xCF\x11\xA6\xD9\x00\xAA\x00\x62\xCE\x6C",
        "Microsoft's ASF and WMV formats are proprietary and no qualifying engine exists",
    ),
    (
        "flv.mov",
        "FLV",
        b"FLV\x01\x05\x00\x00\x00\x09\x00\x00\x00\x00",
        "its specification licence has not been confirmed",
    ),
    (
        "ogv.webm",
        "OGV",
        b"OggS\x00\x02\x00\x00\x00\x00\x00\x00\x00\x00\x01\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x01\x2A\x80theora",
        "it needs Theora video, and no engine qualifies",
    ),
];

fn options() -> ConvertOptions {
    ConvertOptions {
        to: OutputFormat::ThreeGp,
        ..Default::default()
    }
}

#[test]
fn a_container_iqleb_does_not_read_is_named_when_the_file_is_converted() {
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("out.3gp");
    for (name, format, bytes, reason) in FILES {
        let input = dir.path().join(name);
        std::fs::write(&input, bytes).unwrap();
        let error = convert(&input, &output, &options(), |_| {}).unwrap_err();
        assert_eq!(error.kind(), "video-refused", "{name}: {error}");
        assert_eq!(
            error.to_string(),
            format!(
                "'{}' is in the {format} format, and Iqleb does not convert it: {reason}.",
                input.display()
            )
        );
        assert!(!output.exists());
    }
}

#[test]
fn a_container_iqleb_does_not_read_is_named_when_the_file_is_inspected() {
    let dir = tempfile::tempdir().unwrap();
    for (name, format, bytes, _) in FILES {
        let input = dir.path().join(name);
        std::fs::write(&input, bytes).unwrap();
        let error = inspect(&input, None).unwrap_err().to_string();
        assert!(
            error.contains(&format!("is in the {format} format")),
            "{name}: {error}"
        );
    }
}

#[test]
fn a_file_that_only_starts_like_one_of_them_is_not_given_its_name() {
    let dir = tempfile::tempdir().unwrap();
    for bytes in [
        &b"RIFF\x24\x00\x00\x00WAVEfmt "[..],
        b"OggS\x00\x02\x00\x00\x00\x00\x00\x00\x00\x00\x01\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x01\x13OpusHead",
        b"FLV",
    ] {
        let input = dir.path().join("a.mp4");
        std::fs::write(&input, bytes).unwrap();
        let error = convert(&input, &dir.path().join("out.3gp"), &options(), |_| {})
            .unwrap_err()
            .to_string();
        assert!(!error.contains("is in the"), "{error}");
    }
}
