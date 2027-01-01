use std::path::PathBuf;

use iqleb_core::{
    convert, convert_with_resources, inspect, ConvertOptions, OutputFormat, ResourceArbiter,
};

use super::codecs::TAR_CODECS;
use super::corpus::{seeds, Seed};
use super::support::read_all;

const WRITE_VARIABLE: &str = "IQLEB_WRITE_ARCHIVE_SEEDS";
const FUZZ_TARGET_BUDGET: usize = 256 * 1024 * 1024;
const TARGETS: [&str; 11] = [
    "archive_zip",
    "archive_gzip",
    "archive_tar",
    "archive_targz",
    "archive_zstd",
    "archive_xz",
    "archive_bzip2",
    "archive_lz4",
    "archive_tarzst",
    "archive_tarxz",
    "archive_tarbz2",
];

fn single_file(seed: &Seed) -> bool {
    matches!(seed.extension, "gz" | "zst" | "xz" | "bz2" | "lz4")
}

fn corpus_dir(target: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("fuzz/corpus")
        .join(target)
}

fn committed(seed: &Seed) -> PathBuf {
    corpus_dir(seed.target).join(format!("{}.{}", seed.name, seed.extension))
}

fn outcome(seed: &Seed, bytes: &[u8]) -> String {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join(format!("input.{}", seed.extension));
    std::fs::write(&input, bytes).unwrap();
    let (to, output_name) = if single_file(seed) {
        (OutputFormat::Zip, "output.zip")
    } else {
        (OutputFormat::TarGz, "output.tar.gz")
    };
    let output = dir.path().join(output_name);
    let options = ConvertOptions {
        to,
        archive_level: Some(1),
        ..ConvertOptions::default()
    };
    let resources = ResourceArbiter::new(1, FUZZ_TARGET_BUDGET);
    let result = resources
        .map(&[()], 1, |_| {
            convert_with_resources(&input, &output, &options, &resources, |_| {})
        })
        .pop()
        .unwrap();
    let left: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name != &format!("input.{}", seed.extension))
        .collect();
    match result {
        Ok(_) => {
            assert_eq!(left, [output_name], "{}", seed.name);
            "reads".to_string()
        }
        Err(error) => {
            assert!(left.is_empty(), "{} left {left:?} behind", seed.name);
            assert!(!error.to_string().trim().is_empty(), "{}", seed.name);
            match error.kind() {
                "archive-refused" => error
                    .fields()
                    .into_iter()
                    .find_map(|(name, value)| (name == "refusal").then_some(value))
                    .unwrap(),
                other => other.to_string(),
            }
        }
    }
}

#[test]
fn the_committed_seeds_are_the_built_seeds() {
    let writing = std::env::var_os(WRITE_VARIABLE).is_some();
    let built = seeds();
    for target in TARGETS {
        if writing {
            std::fs::create_dir_all(corpus_dir(target)).unwrap();
        }
        let mut expected: Vec<String> = built
            .iter()
            .filter(|seed| seed.target == target)
            .map(|seed| format!("{}.{}", seed.name, seed.extension))
            .collect();
        expected.sort();
        if writing {
            for entry in std::fs::read_dir(corpus_dir(target)).unwrap() {
                let entry = entry.unwrap();
                if !expected.contains(&entry.file_name().to_string_lossy().into_owned()) {
                    std::fs::remove_file(entry.path()).unwrap();
                }
            }
        }
        let mut present: Vec<String> = std::fs::read_dir(corpus_dir(target))
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        present.sort();
        if writing {
            for seed in built.iter().filter(|seed| seed.target == target) {
                std::fs::write(committed(seed), &seed.bytes).unwrap();
            }
        } else {
            assert_eq!(present, expected, "{target}");
        }
    }
    for seed in &built {
        let on_disk = std::fs::read(committed(seed)).unwrap();
        assert!(
            on_disk == seed.bytes,
            "{} differs from its builder",
            seed.name
        );
    }
}

#[test]
fn every_seed_ends_as_its_expected_outcome() {
    let mismatches: Vec<String> = seeds()
        .into_iter()
        .filter_map(|seed| {
            let bytes = std::fs::read(committed(&seed)).unwrap();
            let got = outcome(&seed, &bytes);
            (got != seed.expect).then(|| format!("{}/{}: {got}", seed.target, seed.name))
        })
        .collect();
    assert!(mismatches.is_empty(), "{mismatches:#?}");
}

#[test]
fn every_target_holds_ten_seeds_and_some_that_read() {
    let built = seeds();
    for target in TARGETS {
        let own: Vec<_> = built.iter().filter(|seed| seed.target == target).collect();
        assert!(own.len() >= 10, "{target} has {} seeds", own.len());
        assert!(own.iter().any(|seed| seed.expect == "reads"), "{target}");
        assert!(own.iter().any(|seed| seed.expect != "reads"), "{target}");
    }
}

#[test]
fn inspection_of_every_seed_returns_a_value_or_a_classified_error() {
    for seed in seeds() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join(format!("input.{}", seed.extension));
        std::fs::write(&input, &seed.bytes).unwrap();
        if let Err(error) = inspect(&input, None) {
            assert!(!error.kind().is_empty(), "{}", seed.name);
            assert!(!error.to_string().trim().is_empty(), "{}", seed.name);
        }
    }
}

#[test]
fn every_seed_that_reads_converts_to_every_compressed_tar_writer_and_back_identically() {
    let mut converted = 0;
    for seed in seeds().into_iter().filter(|seed| seed.expect == "reads") {
        let Some(own) = TAR_CODECS
            .into_iter()
            .find(|codec| codec.tar_extension() == Some(seed.extension))
        else {
            continue;
        };
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join(format!("input.{}", seed.extension));
        std::fs::write(&input, &seed.bytes).unwrap();
        let source = read_all(&input, own.tarred().unwrap()).unwrap();
        for codec in TAR_CODECS.into_iter().filter(|codec| *codec != own) {
            let extension = codec.tar_extension().unwrap();
            let output = dir.path().join(format!("output.{extension}"));
            let options = ConvertOptions {
                to: OutputFormat::from_extension(extension).unwrap(),
                archive_level: Some(1),
                ..ConvertOptions::default()
            };
            convert(&input, &output, &options, |_| {}).unwrap_or_else(|error| {
                panic!("{}/{} to {extension}: {error}", seed.target, seed.name)
            });
            let written = read_all(&output, codec.tarred().unwrap()).unwrap();
            let comparable = |listed: &[super::support::Listed]| -> Vec<(Vec<u8>, Vec<u8>)> {
                listed
                    .iter()
                    .map(|item| (item.entry.name.clone(), item.body.clone()))
                    .collect()
            };
            assert_eq!(
                comparable(&written),
                comparable(&source),
                "{}/{} to {extension}",
                seed.target,
                seed.name
            );
            converted += 1;
        }
    }
    assert!(converted >= 30, "{converted}");
}
