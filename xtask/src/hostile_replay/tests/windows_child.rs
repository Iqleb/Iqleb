use std::path::PathBuf;
use std::time::Duration;

use super::super::cases::Expect;
use super::super::spawn::windows::{ExtendedLimits, MemoryCounters};
use super::super::spawn::{run, Observed};
use super::super::{failures, outcome};
use super::case;

const HELPER: &str =
    "hostile_replay::tests::windows_child::the_helper_child_holds_the_mebibytes_its_budget_names";
const ROOMY_LIMIT_MB: u64 = 1024;

fn helper(hold_mb: u64, limit_mb: u64) -> Observed {
    run(
        &std::env::current_exe().unwrap(),
        &[HELPER.to_string(), "--exact".into(), "--nocapture".into()],
        hold_mb,
        limit_mb,
        Duration::from_secs(120),
    )
    .unwrap()
}

fn system(tool: &str) -> PathBuf {
    PathBuf::from(std::env::var_os("SystemRoot").unwrap())
        .join("System32")
        .join(tool)
}

#[test]
fn the_helper_child_holds_the_mebibytes_its_budget_names() {
    let Some(mebibytes) = std::env::var("IQLEB_MEMORY_BUDGET_MB")
        .ok()
        .and_then(|text| text.parse::<usize>().ok())
    else {
        return;
    };
    let bytes = mebibytes * 1024 * 1024;
    let mut block = Vec::new();
    block.try_reserve_exact(bytes).expect("refused");
    block.resize(bytes, 1u8);
    let touched = block
        .iter()
        .step_by(4096)
        .map(|byte| *byte as usize)
        .sum::<usize>();
    println!("held {mebibytes} MiB in {touched} pages");
}

#[test]
fn the_exit_status_stdout_and_budget_environment_reach_the_report() {
    let ok = helper(1, ROOMY_LIMIT_MB);
    assert!(ok.exited_ok && ok.signal.is_none());
    assert!(
        ok.stdout.contains("held 1 MiB in 256 pages"),
        "{}",
        ok.stdout
    );
    assert!(!ok.truncated);
    let failed = run(
        &system("cmd.exe"),
        &["/c".to_string(), "exit 3".into()],
        1,
        ROOMY_LIMIT_MB,
        Duration::from_secs(60),
    )
    .unwrap();
    assert!(!failed.exited_ok && failed.signal.is_none());
}

#[test]
fn a_child_that_exceeds_the_process_memory_limit_is_reported_as_a_failure() {
    let within = helper(200, ROOMY_LIMIT_MB);
    assert!(within.exited_ok, "{}", within.stdout);
    assert!(failures(
        &case(Expect::Converts),
        &Observed {
            peak_rss_mb: 0,
            ..within
        }
    )
    .is_empty());
    let over = helper(200, 100);
    assert!(!over.exited_ok);
    assert!(!over.stdout.contains("held"), "{}", over.stdout);
    assert_eq!(outcome(&over), "failed-without-kind");
    assert_eq!(
        failures(
            &case(Expect::Converts),
            &Observed {
                peak_rss_mb: 0,
                ..over
            }
        ),
        ["outcome failed-without-kind, expected converts"]
    );
}

#[test]
fn the_peak_working_set_is_read_from_the_exited_child() {
    let big = helper(64, ROOMY_LIMIT_MB);
    assert!(big.peak_rss_mb >= 64, "{}", big.peak_rss_mb);
    assert!(big.peak_rss_mb < 600, "{}", big.peak_rss_mb);
    let small = helper(1, ROOMY_LIMIT_MB);
    assert!(
        small.peak_rss_mb > 0 && small.peak_rss_mb < 64,
        "{}",
        small.peak_rss_mb
    );
}

#[test]
fn a_child_past_the_kill_time_is_reported_as_signal_nine() {
    let killed = run(
        &system("waitfor.exe"),
        &[
            "/t".to_string(),
            "60".into(),
            "IqlebHostileReplayNeverSent".into(),
        ],
        1,
        ROOMY_LIMIT_MB,
        Duration::from_secs(1),
    )
    .unwrap();
    assert_eq!(killed.signal, Some(9));
    assert!(!killed.exited_ok);
    assert_eq!(outcome(&killed), "signal-9");
    assert!(killed.secs < 20.0, "{}", killed.secs);
}

#[test]
fn a_grandchild_left_holding_the_pipe_is_killed_with_the_job() {
    let left = run(
        &system("cmd.exe"),
        &[
            "/c".to_string(),
            "echo left& start /b waitfor /t 60 IqlebHostileReplayGrandchild".into(),
        ],
        1,
        ROOMY_LIMIT_MB,
        Duration::from_secs(30),
    )
    .unwrap();
    assert!(left.stdout.contains("left"), "{}", left.stdout);
}

#[cfg(target_pointer_width = "64")]
#[test]
fn the_job_limit_and_memory_counter_layouts_match_the_64_bit_abi() {
    assert_eq!(size_of::<ExtendedLimits>(), 144);
    assert_eq!(size_of::<MemoryCounters>(), 72);
}
