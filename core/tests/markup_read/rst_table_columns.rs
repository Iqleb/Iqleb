use super::support::*;

const HARAKAT: [&str; 2] = ["مُحَمَّدٌ", "كَتَبَ الدَّرْسَ"];

fn is_mark(character: char) -> bool {
    matches!(u32::from(character), 0x300..=0x36f | 0x64b..=0x652)
}

fn shown(text: &str) -> usize {
    text.chars()
        .filter(|character| !is_mark(*character))
        .count()
}

fn counted(text: &str) -> usize {
    text.chars().count()
}

type Width = fn(&str) -> usize;

fn widths(rows: &[[&str; 2]], width: Width) -> [usize; 2] {
    [0, 1].map(|at| rows.iter().map(|row| width(row[at])).max().unwrap())
}

fn padded(cell: &str, to: usize, width: Width) -> String {
    format!("{cell}{}", " ".repeat(to - width(cell)))
}

fn grid(rows: &[[&str; 2]], width: Width) -> String {
    let [left, right] = widths(rows, width);
    let border = format!("+{}+{}+\n", "-".repeat(left + 2), "-".repeat(right + 2));
    rows.iter().fold(border.clone(), |table, [first, second]| {
        let first = padded(first, left, width);
        let second = padded(second, right, width);
        format!("{table}| {first} | {second} |\n{border}")
    })
}

fn simple(rows: &[[&str; 2]], width: Width) -> String {
    let [left, right] = widths(rows, width);
    let border = format!("{}  {}\n", "=".repeat(left), "=".repeat(right));
    let body = rows.iter().fold(border.clone(), |table, [first, second]| {
        format!("{table}{}  {second}\n", padded(first, left, width))
    });
    body + &border
}

fn assert_cells(table: &str, rows: &[[&str; 2]]) {
    let document = rst(table);
    let expected: Vec<String> = rows.iter().map(|row| row.join(" | ")).collect();
    assert_eq!(plain(&document), expected.join("\n"), "{table}");
    assert!(diagnostic(&document, "table").is_none(), "{table}");
}

#[test]
fn a_grid_table_keeps_cells_with_harakat() {
    let rows = [HARAKAT, ["abc", "def"]];
    assert_cells(&grid(&rows, shown), &rows);
}

#[test]
fn a_grid_table_keeps_cells_with_combining_accents() {
    let rows = [["w\u{305}x", "a\u{332}b\u{332}"], ["e\u{301}", "z"]];
    assert_cells(&grid(&rows, shown), &rows);
}

#[test]
fn a_simple_table_keeps_cells_with_combining_marks() {
    let rows = [["one", "two"], HARAKAT, ["w\u{305}x", "a\u{332}b"]];
    assert_cells(&simple(&rows, shown), &rows);
}

#[test]
fn a_mark_with_no_letter_before_it_stays_in_its_cell() {
    let rows = [["\u{301}a", "\u{64e}b"], ["c", "d"]];
    assert_cells(&grid(&rows, shown), &rows);
    let rows = [["\u{301}a", "b"], ["c", "d"]];
    assert_cells(&simple(&rows, shown), &rows);
}

#[test]
fn many_marks_do_not_move_a_row_onto_the_border_of_a_narrow_column() {
    let table = "+------+----+\n| مُحَمَّد | ab |\n+------+----+\n";
    assert_cells(table, &[["مُحَمَّد", "ab"]]);
}

#[test]
fn a_table_padded_by_character_count_still_reads() {
    let short = [["a\u{301}\u{332}b", "c"], ["defgh", "i"]];
    assert_cells(&simple(&short, counted), &short);
    let rows = [["head", "head"], HARAKAT, ["w\u{305}x", "a\u{332}b"]];
    assert_cells(&grid(&rows, counted), &rows);
    assert_cells(&simple(&rows, counted), &rows);
}

#[test]
fn a_table_with_a_column_span_is_read_by_shown_width() {
    let border = "=====  =====  =====\n";
    let rows =
        "\u{4e2d}\u{4e2d}\u{4e2d}\u{4e2d}   b  z\n       q\n------------  -----\n1      2      3\n";
    let text = plain(&rst(&format!("{border}{rows}{border}")));
    assert_eq!(
        text,
        "\u{4e2d}\u{4e2d}\u{4e2d}\u{4e2d}   b q |  | z\n1 | 2 | 3"
    );
}

#[test]
fn wide_characters_counted_as_one_do_not_move_a_border() {
    let rows = [["\u{4e2d}\u{4e2d}\u{4e2d}\u{4e2d}", "a"], ["bcde", "f"]];
    assert_cells(&grid(&rows, counted), &rows);
}
