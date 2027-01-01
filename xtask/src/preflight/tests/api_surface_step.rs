use super::*;
use crate::api_surface::{Verdict, STEP};

fn earlier() -> Vec<StepResult> {
    let mut results = Vec::new();
    run_step(&mut results, "fmt", None, || Ok(()));
    results
}

#[test]
fn a_check_that_cannot_run_is_recorded_as_a_skip_with_its_reason() {
    let mut results = earlier();
    api_surface_step_with(&mut results, None, || {
        Ok(Verdict::Skip("no registry cache offline".to_string()))
    });
    assert!(matches!(results[0].outcome, Outcome::Pass));
    assert!(
        matches!(&results[1].outcome, Outcome::Skip(reason) if reason == "no registry cache offline")
    );
    assert_eq!(results[1].name, STEP);
}

#[test]
fn a_matching_surface_passes_and_a_differing_one_fails() {
    let mut results = earlier();
    api_surface_step_with(&mut results, None, || Ok(Verdict::Pass));
    api_surface_step_with(&mut results, None, || Err("differs".to_string()));
    assert!(matches!(results[1].outcome, Outcome::Pass));
    assert!(matches!(results[2].outcome, Outcome::Fail));
}

#[test]
fn a_diff_safe_skip_does_not_run_the_check() {
    let mut results = earlier();
    let reason = "only paths that cannot affect api-surface changed vs origin/main [diff-safe]";
    api_surface_step_with(&mut results, Some(reason.to_string()), || {
        panic!("a skipped step must not build anything")
    });
    assert_eq!(results.len(), 2);
    assert!(matches!(&results[1].outcome, Outcome::Skip(text) if text == reason));
}
