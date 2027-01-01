use super::*;
use crate::read::dimensions::limits::{text_cell_size, TextCell};

const BUDGET: u64 = 256 * 1024 * 1024;
const CONVERSION: u64 = 64 * 1024 * 1024;

fn check(cells: u64, size: u64) -> Result<(), IqlebError> {
    reject_if_text_cells_oversized(Path::new("far.xlsb"), "S", cells, size, BUDGET)
}

fn pinned(kind: TextCell, expected: &[(u64, u64, u64)]) {
    for &(units, bytes, size) in expected {
        assert_eq!(text_cell_size(kind, units, bytes), size, "{units} {bytes}");
    }
}

#[test]
fn a_shared_cell_has_its_literal_weights_at_and_around_each_knee() {
    pinned(
        TextCell::Shared,
        &[
            (0, 0, 104),
            (1, 0, 104),
            (0, 1, 105),
            (1, 1, 105),
            (127, 0, 135),
            (128, 0, 136),
            (129, 0, 136),
            (255, 0, 231),
            (256, 0, 232),
            (257, 0, 233),
            (511, 0, 614),
            (512, 0, 616),
            (513, 0, 617),
            (1024, 0, 1128),
            (100, 300, 540),
            (300, 900, 2234),
            (1000, 3000, 10104),
            (32767, 98301, 327774),
        ],
    );
}

#[test]
fn a_table_cell_has_its_literal_weights_at_and_around_each_knee() {
    pinned(
        TextCell::Table,
        &[
            (0, 0, 32),
            (1, 0, 33),
            (0, 1, 32),
            (1, 1, 33),
            (127, 0, 285),
            (128, 0, 288),
            (129, 0, 290),
            (255, 0, 542),
            (256, 0, 544),
            (257, 0, 546),
            (511, 0, 1054),
            (512, 0, 1056),
            (513, 0, 1058),
            (1024, 0, 2080),
            (100, 300, 444),
            (300, 900, 1532),
            (1000, 3000, 5032),
            (32767, 98301, 163867),
        ],
    );
}

#[test]
fn a_inline_cell_has_its_literal_weights_at_and_around_each_knee() {
    pinned(
        TextCell::Inline,
        &[
            (0, 0, 120),
            (1, 0, 122),
            (0, 1, 120),
            (1, 1, 122),
            (127, 0, 500),
            (128, 0, 504),
            (129, 0, 508),
            (255, 0, 1138),
            (256, 0, 1144),
            (257, 0, 1148),
            (511, 0, 2164),
            (512, 0, 2168),
            (513, 0, 2172),
            (1024, 0, 4216),
            (100, 300, 632),
            (300, 900, 3120),
            (1000, 3000, 10120),
            (32767, 98301, 327790),
        ],
    );
}

#[test]
fn inline_text_costs_more_than_shared_text_of_the_same_size() {
    for units in [0, 1, 50, 255, 1_000, 32_767] {
        let inline = text_cell_size(TextCell::Inline, units, units);
        let shared = text_cell_size(TextCell::Shared, units, units);
        assert!(inline > shared, "{units}");
    }
}

#[test]
fn the_cost_per_unit_stops_rising_at_the_knee() {
    for kind in [TextCell::Shared, TextCell::Inline, TextCell::Table] {
        let at = |units| text_cell_size(kind, units, 3 * units);
        let past = at(100_000) - at(99_999);
        assert_eq!(at(200_000) - at(199_999), past);
        assert!(at(1_025) - at(1_024) <= past);
    }
}

#[test]
fn a_sheet_with_text_pays_the_cost_of_a_conversion_once() {
    check(1, BUDGET - CONVERSION).unwrap();
    assert_eq!(
        check(1, BUDGET - CONVERSION + 1).unwrap_err().kind(),
        "needs-memory"
    );
    check(1_000, 0).unwrap();
}

#[test]
fn a_sheet_without_text_pays_nothing() {
    reject_if_text_cells_oversized(Path::new("far.xlsb"), "S", 0, 0, 32).unwrap();
}

#[test]
fn the_limit_is_the_budget_rounded_down_to_whole_cells() {
    let size = BUDGET - CONVERSION;
    check(1, size).unwrap();
    let rounded =
        reject_if_text_cells_oversized(Path::new("far.xlsb"), "S", 1, size - 32, BUDGET + 31);
    rounded.unwrap();
    assert!(
        reject_if_text_cells_oversized(Path::new("far.xlsb"), "S", 1, size + 1, BUDGET).is_err()
    );
}

#[test]
fn the_refusal_names_the_cells_and_the_charged_size() {
    let message = check(10, 4 * BUDGET).unwrap_err().to_string();
    assert!(message.contains("sheet 'S' spans 10 cells"), "{message}");
    assert!(message.contains("~1.1 GiB"), "{message}");
    assert!(message.contains("256.0 MiB"), "{message}");
}

#[test]
fn a_huge_cell_saturates_instead_of_wrapping() {
    for kind in [TextCell::Shared, TextCell::Inline, TextCell::Table] {
        for (units, bytes) in [(u64::MAX, 0), (u64::MAX, u64::MAX), (1 << 63, 0)] {
            assert!(text_cell_size(kind, units, bytes) >= u64::MAX / 1_024);
        }
    }
    assert!(text_cell_size(TextCell::Shared, 0, u64::MAX) >= u64::MAX / 1_024);
    assert!(check(1, u64::MAX).is_err());
}

#[test]
fn the_cost_of_a_huge_cell_is_exact_where_a_term_overflows() {
    pinned(
        TextCell::Shared,
        &[
            (9223372036854775808, 0, 36028797018964071),
            (
                4611686018427387904,
                4611686018427387904,
                4647714815446351975,
            ),
            (0, 9223372036854775808, 9223372036854775912),
            (
                9223372036854775808,
                9223372036854775808,
                9259400833873739879,
            ),
        ],
    );
    pinned(
        TextCell::Table,
        &[
            (9223372036854775808, 0, 9367487224930631711),
            (
                4611686018427387904,
                4611686018427387904,
                4755801206503243807,
            ),
            (0, 9223372036854775808, 32),
            (
                9223372036854775808,
                9223372036854775808,
                9367487224930631711,
            ),
        ],
    );
    pinned(
        TextCell::Inline,
        &[
            (9223372036854775808, 0, 18446744073709551615),
            (
                4611686018427387904,
                4611686018427387904,
                9295429630892703863,
            ),
            (0, 9223372036854775808, 120),
            (
                9223372036854775808,
                9223372036854775808,
                18446744073709551615,
            ),
        ],
    );
}
