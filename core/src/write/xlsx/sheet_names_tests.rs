use super::sheet_names::sheet_names;

fn names(values: &[&str], groups: &[usize]) -> Vec<String> {
    let values: Vec<String> = values.iter().map(|value| value.to_string()).collect();
    sheet_names(&values, groups)
}

fn one(value: &str) -> String {
    names(&[value], &[0]).remove(0)
}

#[test]
fn blank_and_space_values_are_named() {
    assert_eq!(one(""), "(blank)");
    assert_eq!(one(" "), "(spaces)");
    assert_eq!(one("\t\u{a0}"), "(spaces)");
    assert_eq!(
        names(&["", "(blank)", "  ", "\t"], &[0, 1, 2, 3]),
        ["(blank)", "(blank) (2)", "(spaces)", "(spaces) (2)"]
    );
}

#[test]
fn forbidden_characters_become_underscores() {
    assert_eq!(one("a*b?c:d[e]f\\g/h"), "a_b_c_d_e_f_g_h");
    assert_eq!(one("a\nb\u{0}c\u{fffe}\u{ffff}d"), "a_b_c__d");
    assert_eq!(names(&["a/b", "a_b"], &[0, 1]), ["a_b", "a_b (2)"]);
}

#[test]
fn long_values_are_cut_to_31_units() {
    let long = "x".repeat(40);
    assert_eq!(one(&long), "x".repeat(31));
    assert_eq!(one(&"😀".repeat(20)), "😀".repeat(15));
    assert_eq!(one(&format!("{}😀", "x".repeat(30))), "x".repeat(30));
    let other = format!("{long}y");
    assert_eq!(
        names(&[&long, &other], &[0, 1]),
        ["x".repeat(31), format!("{} (2)", "x".repeat(27))]
    );
}

#[test]
fn an_edge_apostrophe_becomes_an_underscore() {
    assert_eq!(one("'quoted'"), "_quoted_");
    assert_eq!(one("'"), "_");
    assert_eq!(one("it's"), "it's");
    assert_eq!(
        one(&format!("{}'x", "a".repeat(30))),
        format!("{}_", "a".repeat(30))
    );
}

#[test]
fn history_is_not_used_as_a_name() {
    assert_eq!(one("History"), "History_");
    assert_eq!(one("HISTORY"), "HISTORY_");
    assert_eq!(
        names(&["history", "History_"], &[0, 1]),
        ["history_", "History_ (2)"]
    );
}

#[test]
fn equal_names_are_numbered() {
    assert_eq!(
        names(&["Paris", "paris", "PARIS (2)", "PARIS"], &[0, 1, 2, 3]),
        ["Paris", "paris (2)", "PARIS (2) (2)", "PARIS (3)"]
    );
    assert_eq!(names(&["ΟΔΟΣ", "οδος"], &[0, 1]), ["ΟΔΟΣ", "οδος (2)"]);
}

#[test]
fn arabic_values_keep_their_text() {
    assert_eq!(
        names(&["دمشق", "حلب"], &[0, 0, 1]),
        ["دمشق", "دمشق (2)", "حلب"]
    );
}

#[test]
fn follow_ons_never_take_a_value_name() {
    assert_eq!(
        names(&["Paris", "Paris (2)"], &[0, 0, 0, 1, 1]),
        [
            "Paris",
            "Paris (3)",
            "Paris (4)",
            "Paris (2)",
            "Paris (2) (2)"
        ]
    );
}
