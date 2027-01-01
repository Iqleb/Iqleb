use iqleb_core::OutputFormat;

use super::support::{entries, names, run, staged};

const FILTERS: [(&str, OutputFormat); 4] = [
    ("tree.tar.zst", OutputFormat::TarZst),
    ("tree.tar.xz", OutputFormat::TarXz),
    ("tree.tar.bz2", OutputFormat::TarBz2),
    ("tree.tar", OutputFormat::Tar),
];

#[test]
fn tar_written_with_each_filter_matches_the_plain_tar_through_zip_and_tar() {
    let dir = tempfile::tempdir().unwrap();
    let plain = staged(dir.path(), "tree.tar", "plain.tar");
    let expected = entries(&plain);
    assert!(expected.len() >= 4);
    for (fixture, output) in FILTERS {
        let input = staged(dir.path(), fixture, fixture);
        for to in [OutputFormat::Zip, OutputFormat::Tar] {
            if to == OutputFormat::Tar && fixture == "tree.tar" {
                continue;
            }
            let archive = dir
                .path()
                .join(format!("from-{fixture}.{}", to.extension()));
            run(&input, &archive, to).unwrap();
            let listed = entries(&archive);
            assert_eq!(listed, expected, "{fixture} to {to:?}");
        }
        if output != OutputFormat::Tar {
            let repacked = dir.path().join(format!("again.{}", output.extension()));
            run(&plain, &repacked, output).unwrap();
            assert_eq!(entries(&repacked), expected, "plain tar to {output:?}");
            let round = dir.path().join("round.tar");
            run(&repacked, &round, OutputFormat::Tar).unwrap();
            assert_eq!(entries(&round), expected, "{output:?} back to tar");
        }
    }
}

#[test]
fn every_compressed_tar_converts_to_every_other_one() {
    let dir = tempfile::tempdir().unwrap();
    let expected = entries(&staged(dir.path(), "tree.tar", "plain.tar"));
    for (fixture, _) in &FILTERS[..3] {
        let input = staged(dir.path(), fixture, fixture);
        for (own, to) in &FILTERS {
            if own == fixture {
                continue;
            }
            let output = dir.path().join(format!("{fixture}.to.{}", to.extension()));
            run(&input, &output, *to)
                .unwrap_or_else(|error| panic!("{fixture} to {to:?}: {error}"));
            assert_eq!(entries(&output), expected, "{fixture} to {to:?}");
        }
    }
}

#[test]
fn a_tar_extension_with_the_wrong_filter_inside_is_found_by_content() {
    let dir = tempfile::tempdir().unwrap();
    let input = staged(dir.path(), "tree.tar.xz", "mislabelled.tar.zst");
    let output = dir.path().join("out.zip");
    run(&input, &output, OutputFormat::Zip).unwrap();
    assert_eq!(names(dir.path()), ["mislabelled.tar.zst", "out.zip"]);
}
