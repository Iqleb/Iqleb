use super::support::{adoc, markdown};

const TABLE: &str = "|===\n|A |B\n|1 |2\n|===\n";

#[test]
fn column_counts_past_the_integer_range_read_as_no_column_count() {
    let plain = markdown(&adoc(TABLE));
    for cols in [
        "18446744073709551615*,1*",
        "18446744073709551615*,2*",
        "1,18446744073709551615*",
    ] {
        let text = format!("[cols=\"{cols}\"]\n{TABLE}");
        assert_eq!(markdown(&adoc(&text)), plain, "{cols}");
    }
}

#[test]
fn column_counts_are_added_up() {
    let counted = markdown(&adoc(&format!("[cols=\"2*,1,1*\"]\n{TABLE}")));
    assert_eq!(counted.lines().next().unwrap(), "| A | B | 1 | 2 |");
}

#[test]
fn a_bare_column_count_gives_that_many_columns() {
    let expected = markdown(&adoc("|===\n|a |b |c\n|d |e |f\n|===\n"));
    for cols in ["3", "\"3\"", "\" 3 \"", "\"1;1;1\"", "\"1, 2*\""] {
        let text = format!("[cols={cols}]\n|===\n|a\n|b\n|c\n|d\n|e\n|f\n|===\n");
        assert_eq!(markdown(&adoc(&text)), expected, "{cols}");
    }
}

#[test]
fn a_column_count_of_zero_leaves_the_first_line_to_decide() {
    let table = "|===\n|a |b |c\n|d |e |f\n|===\n";
    let counted = markdown(&adoc(&format!("[cols=\"0\"]\n{table}")));
    assert_eq!(counted, markdown(&adoc(table)));
}
