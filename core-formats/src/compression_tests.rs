use crate::*;
use std::path::PathBuf;

#[test]
fn compressed_double_extensions_resolve_to_the_inner_format_in_any_case() {
    for (name, expected) in [
        ("report.CSV.GZ", InputFormat::Csv),
        ("report.CSV.XZ", InputFormat::Csv),
    ] {
        assert_eq!(
            InputFormat::from_path(&PathBuf::from(name)),
            Ok(expected),
            "{name}"
        );
    }
}

#[test]
fn compression_is_detected_from_the_trailing_suffix() {
    for (name, expected) in [
        ("a.csv.gz", Compression::Gzip),
        ("a.csv.zst", Compression::Zstd),
        ("a.csv.ZSTD", Compression::Zstd),
        ("a.csv.bz2", Compression::Bzip2),
        ("a.csv.XZ", Compression::Xz),
        ("a.csv.lzma", Compression::Lzma),
        ("a.csv", Compression::None),
    ] {
        assert_eq!(
            Compression::from_path(&PathBuf::from(name)),
            expected,
            "{name}"
        );
    }
}

#[test]
fn the_compression_list_matches_what_from_path_recognizes() {
    for ext in COMPRESSION_EXTENSIONS {
        let path = PathBuf::from(format!("report.csv.{ext}"));
        assert!(
            Compression::from_path(&path).is_compressed(),
            ".{ext} is listed in COMPRESSION_EXTENSIONS but from_path doesn't decode it"
        );
    }
    for ext in ["zip", "lz4", "br", "gzip", "zs", "csv"] {
        assert!(
            !COMPRESSION_EXTENSIONS.contains(&ext),
            "test alphabet overlaps the real list at .{ext}"
        );
        let path = PathBuf::from(format!("report.csv.{ext}"));
        assert!(
            !Compression::from_path(&path).is_compressed(),
            ".{ext} decodes but is missing from COMPRESSION_EXTENSIONS"
        );
    }
}

#[test]
fn a_compression_suffix_is_admitted_only_over_a_streaming_text_format() {
    for ext in INPUT_EXTENSIONS {
        let format = InputFormat::from_extension(ext).expect("registered extension");
        for wrapper in COMPRESSION_EXTENSIONS {
            let path = PathBuf::from(format!("source.{ext}.{wrapper}"));
            if format == InputFormat::Tar && *wrapper == "gz" {
                assert_eq!(InputFormat::from_path(&path), Ok(InputFormat::TarGz));
            } else if format == InputFormat::Tar
                && matches!(*wrapper, "zst" | "zstd" | "xz" | "bz2")
            {
                let expected = match *wrapper {
                    "xz" => InputFormat::TarXz,
                    "bz2" => InputFormat::TarBz2,
                    _ => InputFormat::TarZst,
                };
                assert_eq!(InputFormat::from_path(&path), Ok(expected), "{wrapper}");
            } else if format.reads_compressed() {
                assert_eq!(InputFormat::from_path(&path), Ok(format), "{ext}.{wrapper}");
            } else {
                assert_eq!(
                    InputFormat::from_path(&path),
                    Err(UnsupportedInput::Compression(UnsupportedCompressedInput {
                        path: path.display().to_string(),
                    })),
                    "{ext}.{wrapper}"
                );
            }
        }
        assert_eq!(
            InputFormat::from_path(&PathBuf::from(format!("source.{ext}"))),
            Ok(format),
            "an uncompressed .{ext} must stay admitted"
        );
    }
}

#[test]
fn the_decompressed_list_matches_what_reads_compressed_admits() {
    for ext in INPUT_EXTENSIONS {
        let format = InputFormat::from_extension(ext).expect("registered extension");
        assert_eq!(
            DECOMPRESSED_INPUT_EXTENSIONS.contains(ext),
            format.reads_compressed(),
            ".{ext} disagrees between DECOMPRESSED_INPUT_EXTENSIONS and reads_compressed"
        );
    }
    for ext in DECOMPRESSED_INPUT_EXTENSIONS {
        assert!(
            INPUT_EXTENSIONS.contains(ext),
            ".{ext} is decompressed but not a registered input extension"
        );
    }
}

#[test]
fn the_compression_refusal_lists_every_extension_it_still_decompresses() {
    let message = UnsupportedCompressedInput {
        path: "source.parquet.gz".to_string(),
    }
    .to_string();
    assert!(message.contains("'source.parquet.gz'"), "{message}");
    for ext in DECOMPRESSED_INPUT_EXTENSIONS {
        assert!(
            message.contains(&format!(".{ext}")),
            "the refusal doesn't mention .{ext}: {message}"
        );
    }
}

#[test]
fn a_bare_compression_suffix_with_no_inner_extension_is_unsupported_except_as_an_archive() {
    for ext in COMPRESSION_EXTENSIONS {
        let path = PathBuf::from(format!("archive.{ext}"));
        let expected = match *ext {
            "gz" => Ok(InputFormat::Gzip),
            "zst" | "zstd" => Ok(InputFormat::Zstd),
            "xz" => Ok(InputFormat::Xz),
            "bz2" => Ok(InputFormat::Bzip2),
            _ => Err(UnsupportedInput::Format(UnsupportedInputFormat {
                path: path.display().to_string(),
            })),
        };
        assert_eq!(
            InputFormat::from_path(&path),
            expected,
            ".{ext} without an inner extension must read as an unrecognized extension, except as an archive of one file"
        );
    }
}
