use super::super::cell_ref::SCAN_STEPS;
use super::super::relationships::related_target;
use crate::test_support::Lcg;

const COUNT: usize = 2048;
const SLACK: usize = 256;

fn part(rng: &mut Lcg, open: &str, count: usize) -> String {
    let mut part = String::new();
    for _ in 0..count {
        part.push_str(&format!(
            "{open} Id=\"r{}\" Type=\"t{}\" ",
            rng.next(),
            rng.next()
        ));
    }
    part.push('>');
    part
}

fn steps_of(work: impl FnOnce()) -> usize {
    SCAN_STEPS.with(|total| total.set(0));
    work();
    SCAN_STEPS.with(|total| total.get())
}

fn assert_linear(small: usize, large: usize) {
    assert!(small > 0);
    assert!(
        large <= 8 * small + SLACK,
        "{COUNT} units took {large} steps, {} units took {small}",
        COUNT / 8
    );
}

#[test]
fn xlsx_relationship_scan_steps_grow_linearly_from_n_to_8n() {
    let steps = |count| {
        let rels = part(&mut Lcg(7), "<Relationship", count);
        steps_of(|| {
            assert!(related_target(&rels, "/styles", "xl").is_none());
        })
    };
    assert_linear(steps(COUNT / 8), steps(COUNT));
}
