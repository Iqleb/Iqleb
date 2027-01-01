use crate::IqlebError;
use arrow::error::ArrowError;
use parquet::errors::ParquetError;
use std::io::Error as IoError;
use std::path::Path;

const CODES: [i32; 3] = [27, 28, 30];

fn system(code: i32) -> String {
    IoError::from_raw_os_error(code).to_string()
}

fn text(error: &IqlebError) -> String {
    match error {
        IqlebError::WriteFailed { detail, .. } => detail.to_string(),
        other => panic!("not a write failure: {other:?}"),
    }
}

fn assert_system_text(error: &IqlebError, expected: &str) {
    assert_eq!(text(error), expected);
    assert!(!text(error).contains("Os {"));
}

#[test]
fn a_parquet_failure_carries_the_system_text_without_the_library_prefix() {
    for code in CODES {
        let expected = &system(code);
        let io = IoError::from_raw_os_error(code);
        let error =
            IqlebError::write_error(Path::new("o.parquet"), ParquetError::External(Box::new(io)));
        assert_system_text(&error, expected);
        let from_io = IqlebError::write_error(
            Path::new("o.parquet"),
            ParquetError::from(IoError::from_raw_os_error(code)),
        );
        assert_system_text(&from_io, expected);
    }
}

#[test]
fn an_arrow_failure_carries_the_system_text_without_the_library_prefix() {
    for code in CODES {
        let expected = &system(code);
        let io = IoError::from_raw_os_error(code);
        let error = IqlebError::write_error(
            Path::new("o.arrow"),
            ArrowError::IoError(io.to_string(), io),
        );
        assert_system_text(&error, expected);
    }
}

fn image_failure(format: &'static str, source: IoError) -> IqlebError {
    crate::image::map_error(
        Path::new("in.png"),
        Path::new("o.img"),
        iqleb_image::ImageError::EncodeFailed {
            format,
            source: image::ImageError::IoError(source),
        },
    )
}

#[test]
fn an_image_encoder_failure_carries_the_system_text_without_the_format_prefix() {
    for format in ["PNG", "TIFF", "BMP", "WebP", "GIF", "JPEG"] {
        for code in CODES {
            let expected = &system(code);
            let error = image_failure(format, IoError::from_raw_os_error(code));
            assert_system_text(&error, expected);
        }
    }
}

#[test]
fn a_png_failure_that_only_carries_the_system_text_is_reduced_to_it() {
    let error = image_failure("PNG", IoError::other(system(27)));
    assert_system_text(&error, &system(27));
}

#[test]
fn a_non_system_image_encoder_failure_keeps_its_format_prefix() {
    let error = image_failure("PNG", IoError::other("boom"));
    assert_eq!(text(&error), "PNG: boom");
}

#[test]
fn a_non_system_parquet_failure_keeps_its_text() {
    let error =
        IqlebError::write_error(Path::new("o.parquet"), ParquetError::General("boom".into()));
    assert_eq!(text(&error), "Parquet error: boom");
}

#[test]
fn a_temp_folder_failure_names_the_temp_folder_as_the_path() {
    let error = IqlebError::temp_unusable("the staged thing", IoError::from_raw_os_error(28));
    let folder = std::env::temp_dir().display().to_string();
    match &error {
        IqlebError::WriteFailed { path, .. } => assert_eq!(path, &folder),
        other => panic!("{other:?}"),
    }
    assert_eq!(
        text(&error),
        format!(
            "couldn't write the staged thing in the temporary directory {folder}: {}. Free space there, make it writable, or point TMPDIR (TMP on Windows) at another folder, then try again.",
            system(28)
        )
    );
}

#[test]
fn an_xlsx_panic_message_is_reduced_to_the_system_text() {
    for code in CODES {
        let expected = &system(code);
        let message = format!(
            "Couldn't write to xml file: {:?}",
            IoError::from_raw_os_error(code)
        );
        assert_eq!(&crate::write::xlsx::system_text(message), expected);
    }
    assert_eq!(crate::write::xlsx::system_text("plain".into()), "plain");
}

#[test]
fn a_staging_failure_wrapped_with_its_path_is_reduced_to_the_system_cause() {
    let missing = tempfile::Builder::new()
        .prefix("iqleb-document-")
        .tempdir_in("/nonexistent-iqleb-folder")
        .unwrap_err();
    assert!(missing.to_string().contains("iqleb-document-"));
    let cause = crate::error::cause_text(&missing);
    let expected = std::fs::create_dir("/nonexistent-iqleb-folder/iqleb-document-")
        .unwrap_err()
        .to_string();
    assert_eq!(cause, expected);
    assert_eq!(crate::error::cause_text(&IoError::other("plain")), "plain");
}
