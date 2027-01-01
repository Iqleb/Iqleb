use super::*;

const BUDGET: u64 = 64 * 1024 * 1024;
const CELL: u64 = 128;
const FORMULA: u64 = 96;
const STRING: u64 = 32;
const TEXT: u64 = 4;
const ENTRY: u64 = 48;
const MIB: u64 = 1024 * 1024;

fn load(cells: u64, formulas: u64, strings: u64, text: u64) -> XlsLoad {
    XlsLoad {
        cells,
        formulas,
        strings,
        text,
    }
}

fn check_table(load: XlsLoad, table: XlsTable, budget: u64) -> Result<(), IqlebError> {
    reject_if_xls_oversized(Path::new("far.xls"), "S", load, table, budget)
}

fn check(load: XlsLoad, table_bytes: u64, budget: u64) -> Result<(), IqlebError> {
    let table = XlsTable {
        entries: 0,
        bytes: table_bytes,
    };
    check_table(load, table, budget)
}

fn entries(count: u64) -> XlsTable {
    XlsTable {
        entries: count,
        bytes: 0,
    }
}

fn refused(load: XlsLoad, table: u64, budget: u64) -> bool {
    check(load, table, budget).is_err_and(|error| error.kind() == "needs-memory")
}

#[test]
fn each_part_of_the_load_is_charged_its_own_rate() {
    for (rate, build) in [
        (CELL, load as fn(u64, u64, u64, u64) -> XlsLoad),
        (FORMULA, |n, _, _, _| load(0, n, 0, 0)),
        (STRING, |n, _, _, _| load(0, 0, n, 0)),
        (TEXT, |n, _, _, _| load(0, 0, 0, n)),
    ] {
        let limit = BUDGET / rate;
        check(build(limit, 0, 0, 0), 0, BUDGET).unwrap();
        assert!(refused(build(limit + 1, 0, 0, 0), 0, BUDGET), "{rate}");
    }
}

#[test]
fn the_string_table_is_charged_one_byte_per_byte() {
    check(load(0, 0, 0, 0), BUDGET, BUDGET).unwrap();
    assert!(refused(load(0, 0, 0, 0), BUDGET + 1, BUDGET));
}

#[test]
fn each_entry_of_the_string_table_is_charged_its_own_rate() {
    let limit = BUDGET / ENTRY;
    check_table(load(0, 0, 0, 0), entries(limit), BUDGET).unwrap();
    let error = check_table(load(0, 0, 0, 0), entries(limit + 1), BUDGET).unwrap_err();
    assert_eq!(error.kind(), "needs-memory");
}

#[test]
fn the_entries_and_the_bytes_of_the_table_are_charged_together() {
    let table = XlsTable {
        entries: 1_000,
        bytes: 5_000,
    };
    let exact = 1_000 * ENTRY + 5_000;
    let budget = exact.next_multiple_of(32);
    check_table(load(0, 0, 0, 0), table, budget).unwrap();
    let error = check_table(load(0, 0, 0, 0), table, budget - 32).unwrap_err();
    assert_eq!(error.kind(), "needs-memory");
}

#[test]
fn table_entries_that_would_wrap_are_refused() {
    for count in [1 << 60, u64::MAX] {
        let error = check_table(load(0, 0, 0, 0), entries(count), BUDGET).unwrap_err();
        assert_eq!(error.kind(), "needs-memory");
    }
    let table = XlsTable {
        entries: u64::MAX / ENTRY,
        bytes: u64::MAX,
    };
    assert!(check_table(load(0, 0, 0, 0), table, BUDGET).is_err());
}

#[test]
fn the_figure_in_the_refusal_is_rounded_up_so_the_budget_it_names_is_accepted() {
    for cells in [1_000_001u64, 1_234_567, 2_222_222, 3_000_017, 5_000_003] {
        let message = check(load(cells, 0, 0, 0), 0, BUDGET)
            .unwrap_err()
            .to_string();
        let figure = message
            .split("(~")
            .nth(1)
            .unwrap()
            .split(')')
            .next()
            .unwrap();
        let (number, unit) = figure.split_once(' ').unwrap();
        assert_eq!(unit, "MiB", "{message}");
        let shown: f64 = number.parse().unwrap();
        let charged = cells * CELL;
        assert!(
            shown * MIB as f64 >= charged as f64,
            "{figure} for {charged}"
        );
        let budget = (shown.ceil() as u64) * MIB;
        check(load(cells, 0, 0, 0), 0, budget).unwrap();
    }
}

#[test]
fn the_parts_are_charged_together() {
    let mixed = load(1_000, 700, 500, 3_000);
    let exact = 1_000 * CELL + 700 * FORMULA + 500 * STRING + 3_000 * TEXT + 9_000;
    let budget = exact.next_multiple_of(32);
    check(mixed, 9_000, budget).unwrap();
    assert!(refused(mixed, 9_000, budget - 32));
}

#[test]
fn cells_and_text_that_each_fit_are_refused_together() {
    let cells = BUDGET / 2 / CELL + 1;
    let text = BUDGET / 2 / TEXT + 1;
    check(load(cells, 0, 0, 0), 0, BUDGET).unwrap();
    check(load(0, 0, 0, text), 0, BUDGET).unwrap();
    assert!(refused(load(cells, 0, 0, text), 0, BUDGET));
}

#[test]
fn the_budget_is_taken_in_whole_thirty_two_byte_units() {
    let cells = 1_000;
    let exact = cells * CELL;
    check(load(cells, 0, 0, 0), 0, exact + 31).unwrap();
    assert!(refused(load(cells, 0, 0, 0), 0, exact - 1));
    assert!(refused(load(cells + 1, 0, 0, 0), 0, exact + 31));
    assert!(refused(load(cells, 0, 0, 0), 5, exact + 31));
    check(load(cells, 0, 0, 0), 5, exact + 32).unwrap();
}

#[test]
fn a_product_that_would_wrap_is_refused() {
    for huge in [
        load(1 << 57, 0, 0, 0),
        load(0, 1 << 57, 0, 0),
        load(0, 0, 1 << 59, 0),
        load(0, 0, 0, 1 << 62),
        load(u64::MAX, u64::MAX, u64::MAX, u64::MAX),
    ] {
        assert!(refused(huge, 0, BUDGET));
    }
}

#[test]
fn a_sum_that_would_wrap_is_refused() {
    let half = u64::MAX / CELL;
    assert!(refused(load(half, half, 0, 0), 0, BUDGET));
    assert!(refused(load(0, 0, 0, 0), u64::MAX, BUDGET));
    assert!(refused(load(half, 0, 0, 0), u64::MAX, BUDGET));
}

#[test]
fn the_refusal_names_the_cells_and_the_whole_charge_with_text_present() {
    let message = check(load(10, 0, 0, BUDGET), 0, BUDGET)
        .unwrap_err()
        .to_string();
    assert!(message.contains("sheet 'S' spans 10 cells"), "{message}");
    assert!(message.contains("~256.1 MiB"), "{message}");
    assert!(message.contains("64.0 MiB"), "{message}");
}

#[test]
fn loads_add_and_subtract_without_wrapping() {
    let one = load(1, 2, 3, 4);
    let two = load(10, 20, 30, 40).plus(one);
    assert_eq!(
        [two.cells, two.formulas, two.strings, two.text],
        [11, 22, 33, 44]
    );
    let back = two.minus(one);
    assert_eq!(
        [back.cells, back.formulas, back.strings, back.text],
        [10, 20, 30, 40]
    );
    let under = one.minus(two);
    assert_eq!(
        [under.cells, under.formulas, under.strings, under.text],
        [0, 0, 0, 0]
    );
    let over = load(u64::MAX, u64::MAX, u64::MAX, u64::MAX).plus(two);
    assert_eq!(
        [over.cells, over.formulas, over.strings, over.text],
        [u64::MAX; 4]
    );
}
