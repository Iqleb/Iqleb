use super::{grid, GRID_STEPS};
use crate::test_support::Xorshift;

fn table(items: usize, parts: &[&str]) -> Vec<String> {
    let mut seed = Xorshift(0x9e37_79b9);
    let border = format!("+{}", "-+".repeat(items));
    let mut lines = vec![border.clone()];
    lines.extend((0..items).map(|_| parts[seed.index(parts.len())].to_owned()));
    lines.push(border);
    lines
}

fn read(lines: &[String]) -> (Vec<Vec<String>>, bool) {
    let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
    let table = grid(&lines).unwrap();
    let joined = |row: Vec<Vec<String>>| row.iter().map(|cell| cell.join(" ")).collect();
    (
        table.rows.into_iter().map(joined).collect(),
        table.simplified,
    )
}

fn steps(items: usize, parts: &[&str], rows: usize) -> usize {
    let lines = table(items, parts);
    GRID_STEPS.with(|steps| steps.set(0));
    let (read, simplified) = read(&lines);
    assert_eq!((read.len(), simplified), (rows, true));
    assert!(read.iter().all(|row| row.len() == items));
    GRID_STEPS.with(std::cell::Cell::get)
}

#[test]
fn seeded_grids_are_read_with_work_in_step_with_the_file() {
    let families: [(&[&str], usize); 2] = [
        (&["|", "| |", "+-+", "|  "], 0),
        (&["|a", "| b |", "|  "], 1),
    ];
    for (parts, rows) in families {
        let small = steps(300, parts, rows);
        assert!(small > 0);
        let large = steps(8 * 300, parts, rows);
        assert!(large <= 12 * small, "{small} then {large}");
    }
}

#[test]
fn a_line_that_ends_early_keeps_its_cells_and_is_noted() {
    let table = |line: &str| {
        let border = "+---+---+---+";
        read(&[border, line, border].map(str::to_owned))
    };
    let row = |cells: [&str; 3]| vec![cells.map(str::to_owned).to_vec()];
    assert_eq!(table("| a | b | c |"), (row(["a", "b", "c"]), false));
    assert_eq!(table("| a | b | c"), (row(["a", "b", "c"]), false));
    assert_eq!(table("| a | b |"), (row(["a", "b", ""]), false));
    assert_eq!(table("| a | b"), (row(["a", "b", ""]), true));
    assert_eq!(table("| a |"), (row(["a", "", ""]), true));
    assert_eq!(table("| a"), (row(["a", "", ""]), true));
    assert_eq!(
        table("| a   b | c |"),
        (vec![vec!["a   b".to_owned(), "c".to_owned()]], false)
    );
    assert_eq!(table("|"), (Vec::new(), true));
}

#[test]
fn a_table_without_a_last_border_keeps_the_blank_lines_inside_a_cell() {
    let lines = [
        "+---+", "|   |", "| a |", "| b |", "|   |", "|   |", "| c |",
    ];
    let table = grid(&lines).unwrap();
    assert_eq!(table.rows, [[["a", "b", "", "c"]]]);
}
