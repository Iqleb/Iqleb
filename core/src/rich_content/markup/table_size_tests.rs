use super::build::CELLS_BUILT;
use super::{read_markup, MarkupReadError, MarkupSyntax, MAX_TABLE_CELLS};
use crate::test_support::Xorshift;

impl Xorshift {
    fn short_word(&mut self) -> String {
        (0..self.index(3))
            .map(|_| char::from(b'a' + self.index(26) as u8))
            .collect()
    }

    fn joined(&mut self, items: usize, before: &str, after: &str) -> String {
        (0..items)
            .map(|_| format!("{before}{}{after}", self.short_word()))
            .collect()
    }
}

type Family = fn(&mut Xorshift, usize) -> String;

fn first_adoc_family(seed: &mut Xorshift, items: usize) -> String {
    let first = seed.joined(items, "", ",");
    format!(",===\n{first}x\n{},===\n", seed.joined(items, "y", "\n"))
}

fn second_adoc_family(seed: &mut Xorshift, items: usize) -> String {
    let extent = 48 + seed.index(16);
    let cells = seed.joined(8 * items, &format!("{extent}+|"), "\n");
    format!("|===\n{cells}|===\n")
}

fn first_rst_family(seed: &mut Xorshift, items: usize) -> String {
    let border = "=  ".repeat(items);
    let border = border.trim_end();
    format!("{border}\n{}{border}\n", seed.joined(items, "z", "\n"))
}

fn second_rst_family(seed: &mut Xorshift, items: usize) -> String {
    let border = format!("+{}", "-+".repeat(items));
    let rows = seed.joined(items, "|", "\n+-+\n");
    format!("{border}\n{rows}{border}\n")
}

fn third_rst_family(seed: &mut Xorshift, items: usize) -> String {
    let first = seed.joined(items, "", ",");
    let rows = seed.joined(items, "   y", "\n");
    format!(".. csv-table::\n\n   {first}x\n{rows}\n")
}

fn cells_built_for_a_refused_file(text: &str, syntax: MarkupSyntax) -> usize {
    CELLS_BUILT.with(|built| built.set(0));
    let read = read_markup(text, syntax).map(|_| ());
    let refusal = MarkupReadError::LimitExceeded {
        resource: "table cells",
        limit: MAX_TABLE_CELLS,
    };
    assert_eq!(read, Err(refusal));
    CELLS_BUILT.with(std::cell::Cell::get)
}

fn assert_refused_before_building(family: Family, syntax: MarkupSyntax) {
    let mut seed = Xorshift(0x9e37_79b9);
    for items in [300, 8 * 300] {
        let built = cells_built_for_a_refused_file(&family(&mut seed, items), syntax);
        assert!(built <= MAX_TABLE_CELLS + 64, "{items}: {built}");
    }
}

#[test]
fn seeded_asciidoc_tables_are_refused_before_they_are_built() {
    assert_refused_before_building(first_adoc_family, MarkupSyntax::AsciiDoc);
    assert_refused_before_building(second_adoc_family, MarkupSyntax::AsciiDoc);
}

#[test]
fn seeded_rows_over_the_limit_are_refused_before_they_are_split() {
    let mut seed = Xorshift(0x9e37_79b9);
    for items in [MAX_TABLE_CELLS, 8 * MAX_TABLE_CELLS] {
        let row = seed.joined(items, "", ",");
        let adoc = format!(",===\n{row}\n,===\n");
        let rst = format!(".. csv-table::\n\n   {row}\n");
        for (text, syntax) in [(adoc, MarkupSyntax::AsciiDoc), (rst, MarkupSyntax::Rst)] {
            assert_eq!(cells_built_for_a_refused_file(&text, syntax), 0);
        }
    }
}

#[test]
fn a_csv_table_row_is_counted_at_its_own_delimiter_before_it_is_split() {
    let row = ";".repeat(MAX_TABLE_CELLS);
    let rst = format!(".. csv-table::\n   :delim: ;\n\n   {row}\n");
    assert_eq!(cells_built_for_a_refused_file(&rst, MarkupSyntax::Rst), 0);
}

#[test]
fn seeded_rst_tables_are_refused_before_they_are_built() {
    assert_refused_before_building(first_rst_family, MarkupSyntax::Rst);
    assert_refused_before_building(second_rst_family, MarkupSyntax::Rst);
    assert_refused_before_building(third_rst_family, MarkupSyntax::Rst);
}

#[test]
fn the_cell_limit_itself_is_accepted_and_counts_every_table() {
    let table = |rows: usize| {
        format!(
            "|===\n{}|===\n\n",
            format!("|{}|x\n", "|".repeat(98)).repeat(rows)
        )
    };
    let rows = MAX_TABLE_CELLS / 100;
    assert!(read_markup(&table(rows), MarkupSyntax::AsciiDoc).is_ok());
    assert!(read_markup(&table(rows / 2).repeat(2), MarkupSyntax::AsciiDoc).is_ok());
    assert!(read_markup(
        &(table(rows / 2).repeat(2) + &table(1)),
        MarkupSyntax::AsciiDoc
    )
    .is_err());
}

#[test]
fn rst_tables_share_one_cell_limit() {
    let border = "= ".repeat(100);
    let border = border.trim_end();
    let table = format!("{border}\n{}{border}\n\n", "x\n".repeat(190));
    assert!(read_markup(&table.repeat(2), MarkupSyntax::Rst).is_ok());
    cells_built_for_a_refused_file(&table.repeat(3), MarkupSyntax::Rst);
}
