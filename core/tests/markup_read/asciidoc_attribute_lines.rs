use super::support::*;

const COLUMNS: &str = "|===\n|a\n|b\n|c\n|d\n|===\n";

#[test]
fn a_role_line_keeps_the_language_of_the_source_block_above_it() {
    for source in [
        "[source,mermaid]\n[.role]\n----\na --> b\n----\n",
        "[source,mermaid]\n[subs=none]\n----\na --> b\n----\n",
    ] {
        assert_eq!(count_of(&adoc(source), "diagram"), 1, "{source}");
    }
}

#[test]
fn the_lines_above_a_table_add_up() {
    let joined = markdown(&adoc(&format!(
        "[cols=\"1,1\",options=\"header\"]\n{COLUMNS}"
    )));
    for lines in [
        "[cols=\"1,1\"]\n[%header]\n",
        "[%header]\n[cols=\"1,1\"]\n",
        "[options=\"header\"]\n[cols=3*]\n[cols=\"1,1\"]\n[.role]\n",
    ] {
        assert_eq!(
            markdown(&adoc(&format!("{lines}{COLUMNS}"))),
            joined,
            "{lines}"
        );
    }
}

#[test]
fn the_credit_of_a_quote_stays_and_a_later_line_replaces_what_it_names() {
    let quote = |lines: &str| plain(&adoc(&format!("{lines}____\nText\n____\n")));
    let joined = quote("[quote,Ada,Notes]\n");
    assert!(
        joined.contains("Ada") && joined.contains("Notes"),
        "{joined}"
    );
    assert_eq!(quote("[quote,Ada,Notes]\n[.role]\n"), joined);
    assert_eq!(quote("[quote,Eve,Notes]\n[quote,Ada]\n"), joined);
    assert_eq!(
        quote("[quote]\n[attribution=Ada]\n[citetitle=Notes]\n"),
        joined
    );
}

#[test]
fn a_page_break_or_a_rule_uses_up_the_lines_above_it() {
    for between in ["<<<", "'''"] {
        let separate = format!("[loweralpha]\n{between}\n[.role]\n. x\n");
        assert!(!plain(&adoc(&separate)).contains("a."), "{between}");
    }
}

#[test]
fn a_line_at_the_end_of_a_delimited_block_does_not_reach_the_next_block() {
    let table = "|===\n|a |b\n|===\n";
    let after = |inner: &str| {
        markdown(&adoc(&format!(
            "====\ntext\n{inner}====\n[%header]\n{table}"
        )))
    };
    assert_eq!(after("[cols=1]\n"), after(""));
}
