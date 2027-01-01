use std::path::Path;

use iqleb_core::{
    allowed_outputs, refine_format_for, CsvOptions, InputFormat, OutputFormat, UnsupportedInput,
};

use super::support::{gunzip, run, staged};

fn resolved(path: &str, to: Option<OutputFormat>) -> Result<InputFormat, UnsupportedInput> {
    let path = Path::new(path);
    InputFormat::from_path(path)
        .map(|format| refine_format_for(path, format, &CsvOptions::default(), to).unwrap())
}

#[test]
fn the_dispatch_matrix_for_gz_names_and_targets() {
    use InputFormat::{Csv, Gzip, Json, Tar, TarGz, Tsv};
    use OutputFormat::{Gz, Parquet, Tar as ToTar, TarGz as ToTarGz, Zip};
    let matrix: [(&str, Option<OutputFormat>, InputFormat); 19] = [
        ("data.csv.gz", None, Csv),
        ("data.csv.gz", Some(Parquet), Csv),
        ("data.csv.gz", Some(OutputFormat::Json), Csv),
        ("data.csv.gz", Some(Zip), Gzip),
        ("data.csv.gz", Some(ToTar), Gzip),
        ("DATA.CSV.GZ", Some(Zip), Gzip),
        ("data.tsv.gz", Some(Zip), Gzip),
        ("data.json.gz", Some(ToTar), Gzip),
        ("data.json.gz", Some(OutputFormat::Csv), Json),
        ("data.gz", None, Gzip),
        ("data.gz", Some(Zip), Gzip),
        ("data.bin.gz", Some(ToTar), Gzip),
        ("data.tar.gz", None, TarGz),
        ("data.tar.gz", Some(Zip), TarGz),
        ("data.tar.gz", Some(ToTar), TarGz),
        ("data.tar.gz", Some(ToTarGz), TarGz),
        ("data.tgz", Some(Zip), TarGz),
        ("data.tar", Some(Gz), Tar),
        ("data.tsv", Some(Zip), Tsv),
    ];
    for (path, to, expected) in matrix {
        assert_eq!(resolved(path, to).unwrap(), expected, "{path} to {to:?}");
    }
}

#[test]
fn other_wrappers_and_unknown_names_keep_their_refusals() {
    assert!(matches!(
        resolved("data.xlsx.zst", Some(OutputFormat::Zip)),
        Err(UnsupportedInput::Compression(_))
    ));
    for name in ["data.xlsx.gz", "data.parquet.gz", "data.zip.gz"] {
        assert!(
            matches!(
                resolved(name, Some(OutputFormat::Zip)),
                Err(UnsupportedInput::Compression(_))
            ),
            "{name}"
        );
    }
    assert_eq!(resolved("data.bin.zst", None).unwrap(), InputFormat::Zstd);
    assert_eq!(
        resolved("data.csv.xz", Some(OutputFormat::Zip)).unwrap(),
        InputFormat::Xz
    );
    assert_eq!(
        resolved("data.csv.xz", Some(OutputFormat::Parquet)).unwrap(),
        InputFormat::Csv
    );
}

#[test]
fn the_registry_lists_exactly_the_gzip_routes() {
    assert_eq!(
        allowed_outputs(InputFormat::Gzip),
        [OutputFormat::Zip, OutputFormat::Tar, OutputFormat::SevenZ]
    );
    assert!(allowed_outputs(InputFormat::Zip).contains(&OutputFormat::Gz));
    assert!(allowed_outputs(InputFormat::Tar).contains(&OutputFormat::Gz));
    assert!(!allowed_outputs(InputFormat::TarGz).contains(&OutputFormat::Gz));
    for tabular in [InputFormat::Csv, InputFormat::Json, InputFormat::Parquet] {
        assert!(!allowed_outputs(tabular).contains(&OutputFormat::Gz));
        assert!(!allowed_outputs(tabular).contains(&OutputFormat::Zip));
    }
    assert_eq!(OutputFormat::Gz.token(), "gz");
    assert_eq!(OutputFormat::Gz.extension(), "gz");
    assert_eq!(OutputFormat::from_token("gz"), Some(OutputFormat::Gz));
}

#[test]
fn a_csv_gz_keeps_its_transparent_decompression_for_tabular_targets() {
    let dir = tempfile::tempdir().unwrap();
    let compressed = staged(dir.path(), "gzip-named.csv.gz", "data.csv.gz");
    let plain = dir.path().join("plain.csv");
    std::fs::write(&plain, gunzip(&compressed)).unwrap();
    for to in [
        OutputFormat::Parquet,
        OutputFormat::Jsonl,
        OutputFormat::Tsv,
    ] {
        let via_gz = dir.path().join(format!("via-gz.{}", to.extension()));
        let direct = dir.path().join(format!("direct.{}", to.extension()));
        let report = run(&compressed, &via_gz, to).unwrap();
        run(&plain, &direct, to).unwrap();
        assert_eq!(report.rows, 3000, "{to:?}");
        assert_eq!(
            std::fs::read(&via_gz).unwrap(),
            std::fs::read(&direct).unwrap(),
            "{to:?}"
        );
    }
}

#[test]
fn a_csv_gz_to_zip_is_the_archive_route_and_keeps_the_csv_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let compressed = staged(dir.path(), "gzip-named.csv.gz", "data.csv.gz");
    let output = dir.path().join("data.zip");
    run(&compressed, &output, OutputFormat::Zip).unwrap();
    assert_eq!(
        super::support::entries(&output),
        [("data.csv".to_string(), gunzip(&compressed))]
    );
}

#[test]
fn a_csv_gz_to_7z_is_the_archive_route_and_keeps_the_csv_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let compressed = staged(dir.path(), "gzip-named.csv.gz", "data.csv.gz");
    let output = dir.path().join("data.7z");
    run(&compressed, &output, OutputFormat::SevenZ).unwrap();
    assert_eq!(
        super::support::entries(&output),
        [("data.csv".to_string(), gunzip(&compressed))]
    );
}

#[test]
fn a_gz_of_a_binary_converts_only_as_an_archive() {
    let dir = tempfile::tempdir().unwrap();
    let blob = staged(dir.path(), "gzip-blob.bin.gz", "blob.bin.gz");
    let error = run(&blob, &dir.path().join("blob.csv"), OutputFormat::Csv).unwrap_err();
    assert_eq!(error.kind(), "unsupported-conversion");
    assert!(!dir.path().join("blob.csv").exists());
}

#[test]
fn a_tar_gz_is_never_read_as_a_plain_gzip() {
    let dir = tempfile::tempdir().unwrap();
    let not_a_tar = staged(dir.path(), "gzip-named.csv.gz", "backup.tar.gz");
    let error = run(
        &not_a_tar,
        &dir.path().join("backup.zip"),
        OutputFormat::Zip,
    )
    .unwrap_err();
    assert!(error.to_string().contains("not a valid TAR"), "{error}");
    assert!(!dir.path().join("backup.zip").exists());
}

#[test]
fn a_gz_holding_a_tar_is_one_entry_until_it_is_named_tar_gz() {
    let dir = tempfile::tempdir().unwrap();
    let empty_tar = vec![0_u8; 10240];
    let plain = dir.path().join("inner.gz");
    std::fs::write(&plain, super::support::gzip(&empty_tar)).unwrap();
    let archive = dir.path().join("inner.zip");
    run(&plain, &archive, OutputFormat::Zip).unwrap();
    assert_eq!(
        super::support::entries(&archive),
        [("inner".to_string(), empty_tar)]
    );
}
