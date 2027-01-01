use std::path::Path;
use std::process::{Command, Stdio};

use crate::xls_early_biff_probe::{outcome, outcome_in, Family};

const CHILD: &str = "IQLEB_XLS_REPAIR_TEMP_CHILD";
const SEEDS: std::ops::RangeInclusive<u64> = 1..=25;
const FAMILY: Family = Family {
    bof: 0x0809,
    version: 0x0200,
    formula: Some(0x0006),
    name: None,
};

fn outcomes_in_child(temp: &Path) -> Vec<String> {
    let test = std::thread::current().name().unwrap().to_string();
    let books = tempfile::tempdir().unwrap();
    let output = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", &test, "--include-ignored", "--nocapture"])
        .env(CHILD, books.path())
        .env("TMPDIR", temp)
        .env("TMP", temp)
        .env("TEMP", temp)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| line.split_once("CHILD-OUTCOME:"))
        .map(|(_, outcome)| outcome.to_owned())
        .collect()
}

#[test]
fn a_repair_that_cannot_be_staged_is_refused_instead_of_reading_the_unrepaired_workbook() {
    if let Some(books) = std::env::var_os(CHILD) {
        for seed in SEEDS {
            println!(
                "CHILD-OUTCOME:{}",
                outcome_in(Path::new(&books), seed, FAMILY)
            );
        }
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("no-such-temp-folder");
    let staged: Vec<String> = SEEDS.map(|seed| outcome(seed, FAMILY)).collect();
    let unstaged = outcomes_in_child(&missing);
    assert_eq!(unstaged.len(), staged.len());
    let mut refused = 0;
    for (seed, (staged, unstaged)) in SEEDS.zip(staged.iter().zip(&unstaged)) {
        if unstaged.starts_with("Failed while writing") {
            assert_eq!(staged, "converted", "seed {seed}");
            assert!(
                unstaged.contains(&missing.display().to_string()),
                "{unstaged}"
            );
            assert!(
                unstaged.contains("repaired copy of this .xls"),
                "{unstaged}"
            );
            refused += 1;
        } else {
            assert_eq!(unstaged, staged, "seed {seed}");
        }
    }
    assert!(refused > 0);
}
