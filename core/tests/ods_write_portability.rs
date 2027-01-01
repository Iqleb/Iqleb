use crate::common::options::options_for;
use std::path::{Path, PathBuf};
use std::process::Command;

use iqleb_core::{convert, inspect, OutputFormat};

const MIB: u64 = 1024 * 1024;
const STAGE_ENV: &str = "IQLEB_ODS_PORTABILITY_STAGE";
const DIR_ENV: &str = "IQLEB_ODS_PORTABILITY_DIR";
const BUDGET_ENV: &str = "IQLEB_MEMORY_BUDGET_MB";
const ROWS: usize = 250;
const COLUMNS: usize = 10;
const CELL_CHARS: usize = 30_000;

fn write_wide_csv(path: &Path) {
    let header = (0..COLUMNS)
        .map(|column| format!("c{column}"))
        .collect::<Vec<_>>()
        .join(",");
    let cell = "x".repeat(CELL_CHARS);
    let row = vec![cell; COLUMNS].join(",");
    let mut csv = format!("{header}\n");
    for _ in 0..ROWS {
        csv.push_str(&row);
        csv.push('\n');
    }
    std::fs::write(path, csv).unwrap();
}

fn content_xml_len(ods: &Path) -> u64 {
    let mut archive = zip::ZipArchive::new(std::fs::File::open(ods).unwrap()).unwrap();
    let size = archive.by_name("content.xml").unwrap().size();
    size
}

fn run_stage(test: &str, stage: &str, dir: &Path, budget_mb: &str) -> std::process::Output {
    Command::new(std::env::current_exe().unwrap())
        .args(["--exact", test, "--nocapture"])
        .env(STAGE_ENV, stage)
        .env(DIR_ENV, dir)
        .env(BUDGET_ENV, budget_mb)
        .output()
        .unwrap()
}

fn log_of(output: &std::process::Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

#[test]
fn a_sheet_above_the_64_mib_floor_writes_on_a_large_budget_and_is_refused_on_a_small_one() {
    let test =
        "ods_write_portability::a_sheet_above_the_64_mib_floor_writes_on_a_large_budget_and_is_refused_on_a_small_one";
    let dir = std::env::var_os(DIR_ENV)
        .map(PathBuf::from)
        .unwrap_or_else(|| tempfile::tempdir().unwrap().keep());
    match std::env::var(STAGE_ENV).as_deref() {
        Ok("write") => {
            let options = options_for(OutputFormat::Ods);
            convert(&dir.join("t.csv"), &dir.join("t.ods"), &options, |_| {}).unwrap();
        }
        Ok("convert") => {
            let options = options_for(OutputFormat::Csv);
            let error =
                convert(&dir.join("t.ods"), &dir.join("back.csv"), &options, |_| {}).unwrap_err();
            assert_eq!(error.kind(), "needs-memory", "{error}");
            assert!(error.to_string().contains("64.0 MiB"), "{error}");
        }
        Ok("inspect") => {
            let error = inspect(&dir.join("t.ods"), None).unwrap_err();
            assert_eq!(error.kind(), "needs-memory", "{error}");
            assert!(error.to_string().contains("64.0 MiB"), "{error}");
        }
        _ => {
            write_wide_csv(&dir.join("t.csv"));
            let written = run_stage(test, "write", &dir, "4096");
            assert!(
                crate::common::passed_one_test(&written),
                "{}",
                log_of(&written)
            );
            assert!(content_xml_len(&dir.join("t.ods")) > 64 * MIB);
            for stage in ["convert", "inspect"] {
                let refused = run_stage(test, stage, &dir, "128");
                assert!(
                    crate::common::passed_one_test(&refused),
                    "{stage}: {}",
                    log_of(&refused)
                );
            }
            let _ = std::fs::remove_dir_all(&dir);
        }
    }
}
