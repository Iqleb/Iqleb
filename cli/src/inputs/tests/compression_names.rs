use super::*;

#[cfg(unix)]
#[test]
fn apply_output_compression_keeps_a_non_utf8_file_name() {
    use std::ffi::OsString;
    use std::os::unix::ffi::OsStringExt;

    let mut name = b"caf\xFF".to_vec();
    name.extend_from_slice(b".json");
    let path = Path::new("dir").join(OsString::from_vec(name.clone()));
    name.extend_from_slice(b".gz");
    let result = apply_output_compression(path, OutputFormat::Json, Some(OutputCompression::Gzip))
        .expect("native name is kept");
    assert_eq!(result, Path::new("dir").join(OsString::from_vec(name)));
}

#[cfg(windows)]
#[test]
fn apply_output_compression_keeps_an_unpaired_surrogate_file_name() {
    use std::ffi::OsString;
    use std::os::windows::ffi::{OsStrExt, OsStringExt};

    let mut wide: Vec<u16> = "caf".encode_utf16().collect();
    wide.push(0xD800);
    wide.extend(".json".encode_utf16());
    let path = Path::new("dir").join(OsString::from_wide(&wide));
    wide.extend(".gz".encode_utf16());
    let result = apply_output_compression(path, OutputFormat::Json, Some(OutputCompression::Gzip))
        .expect("native name is kept");
    let expected = Path::new("dir").join(OsString::from_wide(&wide));
    assert_eq!(result, expected);
    assert_eq!(
        result
            .file_name()
            .unwrap()
            .encode_wide()
            .collect::<Vec<_>>(),
        wide
    );
}

#[test]
fn apply_output_compression_appends_to_a_unicode_file_name() {
    let result = apply_output_compression(
        PathBuf::from("dir/café.json"),
        OutputFormat::Json,
        Some(OutputCompression::Gzip),
    )
    .expect("suffix appended");
    assert_eq!(result, PathBuf::from("dir/café.json.gz"));
}
