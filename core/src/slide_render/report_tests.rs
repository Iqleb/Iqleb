use super::scene::{RenderReport, SEARCH_STEPS};

fn substitution_steps(names: usize) -> usize {
    SEARCH_STEPS.with(|steps| steps.set(0));
    let mut report = RenderReport::default();
    for slide in 1..=2 {
        for name in 0..names {
            report.substituted(&format!("family {name}"), "Noto Sans", slide);
        }
    }
    assert_eq!(report.substitutions.len(), names);
    assert!(report
        .substitutions
        .iter()
        .all(|entry| entry.slides == [1, 2]));
    SEARCH_STEPS.with(|steps| steps.get())
}

#[test]
fn substitution_work_grows_linearly() {
    let (small, large) = (substitution_steps(100), substitution_steps(800));
    assert!(large <= 8 * small + 100, "{small} then {large} steps");
}
