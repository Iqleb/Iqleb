use super::support::*;

fn first_line(text: &str) -> String {
    markdown(&rst(text)).lines().next().unwrap_or("").to_owned()
}

#[test]
fn markup_is_read_next_to_typographic_punctuation() {
    for (open, close) in [
        ("‘", "’"),
        ("“", "”"),
        ("«", "»"),
        ("„", "“"),
        ("「", "」"),
        ("（", "）"),
    ] {
        let text = format!("{open}*one*{close} {open}**two**{close} {open}``three``{close}\n");
        assert_eq!(
            first_line(&text),
            format!("{open}*one*{close} {open}**two**{close} {open}`three`{close}")
        );
    }
    assert_eq!(
        first_line("l’*one*—*two*‐*three*…\n"),
        "l’*one*—*two*‐*three*…"
    );
    assert_eq!(plain(&rst("l’*one*—*two*‐*three*…\n")), "l’one—two‐three…");
}

#[test]
fn a_quoted_marker_is_text() {
    for text in [
        "'*' and \"*\"",
        "(*) or [*] or {*}",
        "‘*’ and “*”",
        "(**) or (**)",
        "[`] or (`)",
    ] {
        assert_eq!(plain(&rst(&format!("{text}\n"))), text);
    }
}

#[test]
fn a_marker_inside_a_word_ends_nothing() {
    assert_eq!(plain(&rst("``a``b`` and *c*d* end\n")), "a``b and c*d end");
}

#[test]
fn an_escaped_marker_ends_nothing() {
    assert_eq!(
        plain(&rst("**\\*** and *\\*x* and `a \\`b`` and :title:`\\*c`\n")),
        "* and *x and a `b` and *c"
    );
    assert_eq!(plain(&rst("*a\\* b*\n")), "a* b");
}

#[test]
fn markup_that_starts_with_a_wide_character_is_read() {
    assert_eq!(plain(&rst("*é* **名前** ``ß``\n")), "é 名前 ß");
}

#[test]
fn a_reference_to_a_name_in_the_document_loses_its_marker() {
    let text =
        "See intro_, 'here_', head-line_, [1]_, [#note]_, [CIT]_, note_ and `the spot`_.\n\n\
        .. _here:\n\nIntro\n=====\n\nHead-line\n---------\n\nThis is _`the spot`.\n\n\
        .. [1] One.\n.. [#note] Two.\n.. [CIT] Three.\n";
    let read = plain(&rst(text));
    assert!(
        read.starts_with("See intro, 'here', head-line, [1], [#note], [CIT], note and the spot."),
        "{read}"
    );
    assert!(read.contains("This is the spot."), "{read}");
}

#[test]
fn a_name_that_nothing_defines_stays_as_typed() {
    let text = "Set m_ and __init__ or [2]_ and object.__attr__ in _this_.";
    assert_eq!(plain(&rst(&format!("{text}\n"))), text);
}

#[test]
fn an_anonymous_reference_loses_its_marker() {
    let read = plain(&rst("Read this__ first.\n\n.. __: https://example.com/\n"));
    assert_eq!(read, "Read this first.");
}

#[test]
fn a_named_link_that_starts_with_h_is_resolved() {
    let text = "See home_ now.\n\n.. _home: https://example.com/\n";
    assert_eq!(first_line(text), "See [home](<https://example.com/>) now.");
}

#[test]
fn an_alias_in_brackets_leads_to_its_target() {
    let text = "See `the page <home_>`_.\n\n.. _home: https://example.com/\n";
    assert_eq!(first_line(text), "See [the page](<https://example.com/>).");
    assert_eq!(plain(&rst("`no alias < home_ >`_\n")), "no alias < home_ >");
}

#[test]
fn a_code_role_keeps_its_backslashes() {
    assert_eq!(
        plain(&rst(r"Use :code:`C:\temp\x` now.")),
        r"Use C:\temp\x now."
    );
}

#[test]
fn an_escaped_underscore_belongs_to_the_address() {
    assert_eq!(
        first_line("Read `<https://example.com/a\\_>`_ now.\n"),
        "Read [https://example.com/a\\_](<https://example.com/a_>) now."
    );
}

#[test]
fn a_role_the_reader_does_not_know_keeps_its_backslashes() {
    assert_eq!(
        plain(&rst(
            r":file:`C:\Users\me`, :regexp:`\d+\.\d+` and :m:`\beta\ x`"
        )),
        r"C:\Users\me, \d+\.\d+ and \beta\ x"
    );
    assert_eq!(
        plain(&rst(".. default-role:: math\n\n`\\sum_i \\alpha_i`\n")),
        r"\sum_i \alpha_i"
    );
}

#[test]
fn a_role_may_hold_the_bracket_that_closes_it() {
    assert_eq!(plain(&rst("(:kbd:`)`) and [:kbd:`]`]\n")), "()) and []]");
}

#[test]
fn an_address_that_ends_in_an_underscore_is_no_alias() {
    let address = "https://example.com/a_";
    let document = rst(&format!("`<{address}>`_ and `text <{address}>`_\n"));
    assert_eq!(plain(&document), format!("{address} and text"));
    assert!(markdown(&document).ends_with(&format!("[text](<{address}>)")));
}

#[test]
fn the_text_of_a_link_is_not_read_as_markup() {
    let document = rst("See `**b** x <https://example.com/>`_ now.\n");
    assert_eq!(plain(&document), "See **b** x now.");
}
