#![cfg(target_os = "linux")]

use super::parquet_wide_schema::{assert_converts, outcomes_for, Outcomes};

#[path = "parquet_page_buffers_charge/seeded.rs"]
mod seeded;

const MIB: usize = 1024 * 1024;
const BUDGET_MB: u64 = 200;

fn outcomes(name: &str, columns: usize, page_bytes: usize) -> Outcomes {
    outcomes_for(
        &format!("parquet_page_buffers_charge::{name}"),
        BUDGET_MB,
        |dir| seeded::one_page_per_column(dir, columns, page_bytes),
    )
}

#[test]
fn pages_that_each_fit_but_not_together_are_refused_for_convert_and_inspect() {
    let result = outcomes(
        "pages_that_each_fit_but_not_together_are_refused_for_convert_and_inspect",
        64,
        4 * MIB,
    );
    let Some((inspected, converted)) = result else {
        return;
    };
    for outcome in [inspected, converted] {
        assert!(outcome.starts_with("needs-memory|"), "{outcome}");
        assert!(
            outcome.contains("64 Parquet columns of page buffers"),
            "{outcome}"
        );
    }
}

#[test]
fn pages_that_fit_together_still_convert() {
    let result = outcomes("pages_that_fit_together_still_convert", 8, MIB);
    assert_converts(result);
}
