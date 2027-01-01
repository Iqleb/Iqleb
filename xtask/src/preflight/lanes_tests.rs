use std::sync::mpsc;
use std::time::Duration;

use super::{run_lanes, Outcome, StepResult};

fn step(name: &str) -> StepResult {
    StepResult::untimed(name, Outcome::Pass)
}

fn lane_steps(overlap: bool, wait: Duration) -> Vec<String> {
    let (node_started, cargo_waits) = mpsc::channel();
    let mut results = vec![step("early")];
    run_lanes(
        overlap,
        move || {
            let _ = node_started.send(());
            (vec![step("node")], String::new())
        },
        |results| {
            let heard = cargo_waits.recv_timeout(wait).is_ok();
            results.push(step(if heard {
                "cargo-beside-node"
            } else {
                "cargo-alone"
            }));
        },
        &mut results,
    );
    results.into_iter().map(|r| r.name).collect()
}

#[test]
fn without_overlap_the_cargo_lane_runs_alone_before_the_node_lane() {
    assert_eq!(
        lane_steps(false, Duration::from_millis(500)),
        ["early", "cargo-alone", "node"]
    );
}

#[test]
fn with_overlap_the_node_lane_runs_while_the_cargo_lane_runs() {
    assert_eq!(
        lane_steps(true, Duration::from_secs(10)),
        ["early", "cargo-beside-node", "node"]
    );
}
