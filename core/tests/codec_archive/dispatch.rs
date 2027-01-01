use std::path::Path;

use iqleb_core::{
    allowed_outputs, refine_format_for, CsvOptions, InputFormat, OutputFormat, UnsupportedInput,
};

use super::support::{entries, run, source, staged, Codec, CODECS};

fn resolved(path: &str, to: Option<OutputFormat>) -> Result<InputFormat, UnsupportedInput> {
    let path = Path::new(path);
    InputFormat::from_path(path)
        .map(|format| refine_format_for(path, format, &CsvOptions::default(), to).unwrap())
}

#[test]
fn the_dispatch_matrix_for_each_compressed_name_and_target() {
    use InputFormat::{Bzip2, Csv, Lz4, Tar, TarBz2, TarXz, TarZst, Xz, Zstd};
    use OutputFormat::{Parquet, Tar as ToTar, Zip};
    let matrix: [(&str, Option<OutputFormat>, InputFormat); 24] = [
        ("data.csv.zst", None, Csv),
        ("data.csv.zst", Some(Parquet), Csv),
        ("data.csv.zst", Some(Zip), Zstd),
        ("data.csv.zst", Some(ToTar), Zstd),
        ("DATA.CSV.ZSTD", Some(Zip), Zstd),
        ("data.csv.xz", Some(Parquet), Csv),
        ("data.csv.xz", Some(Zip), Xz),
        ("data.csv.bz2", Some(Parquet), Csv),
        ("data.csv.bz2", Some(ToTar), Bzip2),
        ("data.zst", None, Zstd),
        ("data.xz", Some(Zip), Xz),
        ("data.bz2", Some(ToTar), Bzip2),
        ("data.bin.zst", Some(Zip), Zstd),
        ("data.lz4", None, Lz4),
        ("data.csv.lz4", Some(Zip), Lz4),
        ("data.csv.lz4", Some(ToTar), Lz4),
        ("data.tar.zst", None, TarZst),
        ("data.tzst", Some(Zip), TarZst),
        ("data.tar.xz", Some(Zip), TarXz),
        ("data.txz", Some(ToTar), TarXz),
        ("data.tar.bz2", Some(Zip), TarBz2),
        ("data.tbz2", Some(Zip), TarBz2),
        ("data.tar", Some(Zip), Tar),
        ("data.tar.zst", Some(ToTar), TarZst),
    ];
    for (path, to, expected) in matrix {
        assert_eq!(resolved(path, to).unwrap(), expected, "{path} to {to:?}");
    }
}

#[test]
fn a_compressed_table_to_7z_is_the_archive_route_for_each_codec() {
    let dir = tempfile::tempdir().unwrap();
    for codec in CODECS {
        let input = staged(dir.path(), &codec.fixture(), &codec.fixture());
        let output = dir.path().join(format!("{}.7z", codec.extension()));
        run(&input, &output, OutputFormat::SevenZ).unwrap();
        assert_eq!(
            entries(&output),
            [("data.csv".to_string(), source("data.csv"))],
            "{codec:?}"
        );
    }
}

#[test]
fn lzma_alone_and_other_wrapped_formats_keep_their_refusals() {
    for name in [
        "data.lzma",
        "data.xlsx.zst",
        "data.parquet.xz",
        "data.zip.bz2",
    ] {
        assert!(
            matches!(
                resolved(name, Some(OutputFormat::Zip)),
                Err(UnsupportedInput::Compression(_) | UnsupportedInput::Format(_))
            ),
            "{name}"
        );
    }
}

#[test]
fn the_new_routes_are_exactly_the_registered_ones() {
    let all = [
        OutputFormat::Zip,
        OutputFormat::Tar,
        OutputFormat::TarGz,
        OutputFormat::TarZst,
        OutputFormat::TarXz,
        OutputFormat::TarBz2,
        OutputFormat::SevenZ,
    ];
    for input in [
        InputFormat::TarGz,
        InputFormat::TarZst,
        InputFormat::TarXz,
        InputFormat::TarBz2,
    ] {
        assert_eq!(allowed_outputs(input), all[..].to_vec(), "{input:?}");
    }
    for input in [
        InputFormat::Zstd,
        InputFormat::Xz,
        InputFormat::Bzip2,
        InputFormat::Lz4,
    ] {
        assert_eq!(
            allowed_outputs(input),
            [OutputFormat::Zip, OutputFormat::Tar, OutputFormat::SevenZ],
            "{input:?}"
        );
    }
    let singles = [
        OutputFormat::Gz,
        OutputFormat::Zst,
        OutputFormat::Xz,
        OutputFormat::Bz2,
        OutputFormat::Lz4,
    ];
    for input in [InputFormat::Zip, InputFormat::Tar] {
        let outputs = allowed_outputs(input);
        for single in singles {
            assert!(outputs.contains(&single), "{input:?} to {single:?}");
        }
    }
}

#[test]
fn tabular_targets_still_decompress_transparently() {
    let dir = tempfile::tempdir().unwrap();
    let plain = dir.path().join("plain.csv");
    std::fs::write(&plain, source("data.csv")).unwrap();
    let expected = dir.path().join("expected.json");
    run(&plain, &expected, OutputFormat::Json).unwrap();
    for codec in [Codec::Zstd, Codec::Xz, Codec::Bzip2] {
        let input = staged(dir.path(), &codec.fixture(), &codec.fixture());
        let output = dir.path().join(format!("{}.json", codec.extension()));
        run(&input, &output, OutputFormat::Json).unwrap();
        assert_eq!(
            std::fs::read(&output).unwrap(),
            std::fs::read(&expected).unwrap(),
            "{codec:?}"
        );
    }
}

#[test]
fn the_same_name_converted_to_zip_takes_the_archive_route() {
    for codec in CODECS {
        let dir = tempfile::tempdir().unwrap();
        let input = staged(dir.path(), &codec.fixture(), &codec.fixture());
        let output = dir.path().join("out.zip");
        run(&input, &output, OutputFormat::Zip).unwrap();
        assert_eq!(
            entries(&output),
            [("data.csv".to_string(), source("data.csv"))]
        );
    }
}
