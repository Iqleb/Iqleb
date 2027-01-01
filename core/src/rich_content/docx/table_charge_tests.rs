use super::tables::TABLE_STEPS;
use super::{read_docx, MAX_MODEL_NODES};

#[path = "../../../tests/common/docx_table_builder.rs"]
mod support;

fn steps_for(seed: u64, cells: usize) -> u64 {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("table.docx");
    support::write_table_docx(&path, &support::seeded_table(seed, cells));
    TABLE_STEPS.with(|steps| steps.set(0));
    let _ = read_docx(&path);
    TABLE_STEPS.with(|steps| steps.get())
}

#[test]
fn docx_table_work_is_linear_and_bounded_by_the_node_limit() {
    for seed in [1, 7, 99] {
        let n = 400;
        let small = steps_for(seed, n);
        let large = steps_for(seed, 8 * n);
        assert!(small > 0);
        assert!(large <= 8 * small + 64, "{large} vs {small}");
        assert!(large <= MAX_MODEL_NODES / 2 + 64, "{large}");
    }
}
