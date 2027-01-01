use iqleb_core::OutputFormat;
use iqleb_formats::archive_level_range;

use super::support::{refusal, run, run_at, staged};

#[test]
fn the_level_table_is_the_range_and_default_every_writer_applies() {
    let dir = tempfile::tempdir().unwrap();
    let input = staged(dir.path(), "data.csv.zst", "data.csv.zst");
    let tar = dir.path().join("data.tar");
    run(&input, &tar, OutputFormat::Tar).unwrap();
    let mut targets = 0;
    for target in OutputFormat::ALL {
        let Some(range) = archive_level_range(target) else {
            continue;
        };
        targets += 1;
        let written = |level: Option<u32>| {
            let output = dir.path().join(format!("out.{}", target.extension()));
            run_at(&tar, &output, target, level)
                .unwrap_or_else(|error| panic!("{target:?} {level:?}: {error}"));
            let bytes = std::fs::read(&output).unwrap();
            std::fs::remove_file(&output).unwrap();
            bytes
        };
        assert_eq!(written(None), written(Some(range.default)), "{target:?}");
        assert_ne!(
            written(Some(range.min)),
            written(Some(range.max)),
            "{target:?}"
        );
        let outside = [range.min.checked_sub(1), Some(range.max + 1)];
        for level in outside.into_iter().flatten() {
            let output = dir.path().join(format!("refused.{}", target.extension()));
            let error = run_at(&tar, &output, target, Some(level)).unwrap_err();
            assert_eq!(refusal(&error), "archive-level-range", "{target:?} {level}");
            assert!(!output.exists(), "{target:?} {level}");
        }
    }
    assert_eq!(targets, 10);
}
