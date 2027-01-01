use proptest::prelude::*;
use proptest::strategy::ValueTree;
use proptest::test_runner::{Config, RngAlgorithm, TestRng, TestRunner};

use crate::generators::{
    any_dataset, any_flat_grid_dataset, Target, LONGEST_SPREADSHEET_NUMBER, MAX_DATE_DAYS,
    MAX_TIMESTAMP_US, MIN_DATE_DAYS, MIN_TIMESTAMP_US,
};
use crate::model::{Cell, ColType, Dataset, Leaf};

pub(crate) fn sample(strategy: impl Strategy<Value = Dataset>, n: usize) -> Vec<Dataset> {
    let mut runner = TestRunner::new_with_rng(
        Config::default(),
        TestRng::deterministic_rng(RngAlgorithm::ChaCha),
    );
    (0..n)
        .map(|_| {
            strategy
                .new_tree(&mut runner)
                .expect("the generator must not reject every draw")
                .current()
        })
        .collect()
}

pub(crate) fn is_boundary(cell: &Cell) -> bool {
    match cell {
        Cell::Int(i) => {
            matches!(*i, i64::MAX | i64::MIN | 0 | -1)
                || i.unsigned_abs() >= LONGEST_SPREADSHEET_NUMBER as u64
        }
        Cell::Float(f) => {
            *f == 0.0 || !f.is_normal() || f.abs() >= 1e300 || f.abs() <= f64::MIN_POSITIVE
        }
        Cell::Timestamp(us) => {
            matches!(*us, MIN_TIMESTAMP_US | MAX_TIMESTAMP_US | 0 | -1)
                || us.abs() > MAX_TIMESTAMP_US / 2
        }
        Cell::Date(d) => matches!(*d, MIN_DATE_DAYS | MAX_DATE_DAYS | 0),
        Cell::Str(s) => s.is_empty() || s.trim().is_empty(),
        Cell::Struct(vs) | Cell::List(vs) => vs.iter().any(is_boundary),
        Cell::Bool(_) | Cell::Null => false,
    }
}

pub(crate) fn cells(d: &Dataset) -> impl Iterator<Item = &Cell> {
    d.columns.iter().flat_map(|c| c.cells.iter())
}

pub(crate) fn leaves(d: &Dataset) -> Vec<Leaf> {
    d.columns
        .iter()
        .flat_map(|c| match &c.ty {
            ColType::Scalar(l) | ColType::List(l) => vec![*l],
            ColType::Struct(fs) => fs.iter().map(|(_, l)| *l).collect(),
        })
        .collect()
}

pub(crate) fn assert_fraction(label: &str, hits: usize, total: usize, floor_percent: usize) {
    let percent = hits * 100 / total;
    println!("coverage: {label}: {hits}/{total} = {percent}% (floor {floor_percent}%)");
    assert!(
        percent >= floor_percent,
        "{label}: {hits}/{total} = {percent}% of generated datasets, \
         floor is {floor_percent}%. A generator that stopped reaching this \
         shape makes both properties weaker without failing them — check \
         what narrowed, and justify it with a named test before lowering \
         this floor."
    );
}

pub(crate) fn assert_shapes_are_reached(label: &str, datasets: &[Dataset]) {
    let n = datasets.len();
    assert_fraction(
        &format!("{label}: a nested (struct or list) column"),
        datasets
            .iter()
            .filter(|d| {
                d.columns
                    .iter()
                    .any(|c| matches!(c.ty, ColType::Struct(_) | ColType::List(_)))
            })
            .count(),
        n,
        35,
    );
    assert_fraction(
        &format!("{label}: a null cell"),
        datasets
            .iter()
            .filter(|d| cells(d).any(Cell::is_null))
            .count(),
        n,
        45,
    );
    assert_fraction(
        &format!("{label}: a boundary value"),
        datasets
            .iter()
            .filter(|d| cells(d).any(is_boundary))
            .count(),
        n,
        45,
    );
    assert_fraction(
        &format!("{label}: more than one column"),
        datasets.iter().filter(|d| d.columns.len() > 1).count(),
        n,
        45,
    );
    assert_fraction(
        &format!("{label}: more than one row"),
        datasets.iter().filter(|d| d.rows() > 1).count(),
        n,
        60,
    );

    for leaf in [
        Leaf::Int,
        Leaf::Float,
        Leaf::Str,
        Leaf::Bool,
        Leaf::Timestamp,
        Leaf::Date,
    ] {
        assert!(
            datasets.iter().any(|d| leaves(d).contains(&leaf)),
            "{label}: no dataset in {n} draws contains a {leaf:?} column — \
             the taxonomy is not covered"
        );
    }
}

#[test]
pub(crate) fn the_typed_generator_reaches_the_interesting_shapes() {
    assert_shapes_are_reached("typed x4", &sample(any_dataset(Target::Typed), 192));
    assert_shapes_are_reached("typed budget", &sample(any_dataset(Target::Typed), 48));
}

#[test]
pub(crate) fn the_flat_grid_generator_reaches_the_interesting_shapes() {
    assert_shapes_are_reached("flat grid x4", &sample(any_flat_grid_dataset(), 128));
    assert_shapes_are_reached("flat grid budget", &sample(any_flat_grid_dataset(), 32));
}
