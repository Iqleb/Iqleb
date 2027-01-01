use super::support::*;

#[test]
fn a_table_with_a_format_is_read_like_its_delimiter_table() {
    let expected = markdown(&adoc(",===\na,\"b,c\"\nd,e\n,===\n"));
    for table in [
        "[format=csv]\n|===\na,\"b,c\"\nd,e\n|===\n",
        "[format=\"csv\"]\n|===\na,\"b,c\"\nd,e\n|===\n",
        "[%header,format=csv]\n|===\na,\"b,c\"\nd,e\n|===\n",
        "[format=tsv]\n|===\na\tb,c\nd\te\n|===\n",
        "[format=dsv]\n|===\na:b,c\nd:e\n|===\n",
        "[format=csv,separator=;]\n|===\na;b,c\nd;e\n|===\n",
        "[format=csv,separator=\\t]\n|===\na\tb,c\nd\te\n|===\n",
        "[separator=!]\n|===\n!a !b,c\n!d !e\n|===\n",
    ] {
        assert_eq!(markdown(&adoc(table)), expected, "{table}");
    }
}

#[test]
fn an_escaped_delimiter_stays_in_its_dsv_cell() {
    let expected = markdown(&adoc("|===\n|key |value\n|url |http://x\n|===\n"));
    for table in [
        "[format=dsv]\n|===\nkey:value\nurl:http\\://x\n|===\n",
        ":===\nkey:value\nurl:http\\://x\n:===\n",
        "[format=dsv,separator=;]\n|===\nkey;value\nurl;http://x\n|===\n",
    ] {
        assert_eq!(markdown(&adoc(table)), expected, "{table}");
    }
    let other = adoc("[format=dsv,separator=;]\n|===\na\\;b;c\\d\n|===\n");
    assert_eq!(plain(&other), "a;b | c\\d");
}

#[test]
fn a_backslash_before_a_csv_delimiter_stays_a_backslash() {
    assert_eq!(plain(&adoc(",===\na\\,b\n,===\n")), "a\\ | b");
}

#[test]
fn a_bracketed_line_in_prose_stays_as_text() {
    for line in ["[--verbose]", "[optional]", "[1]", "[]", "[a, b]"] {
        assert_eq!(
            plain(&adoc(&format!("Run it with\n{line}\nto see more.\n"))),
            format!("Run it with {line} to see more.")
        );
        assert_eq!(
            plain(&adoc(&format!("Run it with\n{line}\n\nNext.\n"))),
            format!("Run it with {line}\n\nNext.")
        );
        assert_eq!(
            plain(&adoc(&format!("* Run it with\n{line}\nto see more.\n"))),
            format!("• Run it with {line} to see more.")
        );
    }
    let usage = "Options:\n[verbose]\n[quiet]\nend.\n";
    assert_eq!(plain(&adoc(usage)), "Options: [verbose] [quiet] end.");
    assert_eq!(
        plain(&adoc("[--verbose]\nshows more.\n")),
        "[--verbose] shows more."
    );
}

#[test]
fn an_attribute_line_after_prose_still_belongs_to_the_next_block() {
    assert_eq!(
        plain(&adoc("Text\n[source,ruby]\n----\nputs 1\n----\n")),
        "Text\n\nputs 1"
    );
    assert_eq!(
        plain(&adoc("Text\n[cols=\"1,1\"]\n|===\n|a |b\n|===\n")),
        "Text\n\na | b"
    );
    assert_eq!(
        plain(&adoc("Text\n[NOTE]\nMind it.\n")),
        "Text\n\nNote: Mind it."
    );
    assert_eq!(plain(&adoc("Text\n[.lead]\nMore.\n")), "Text\n\nMore.");
    assert_eq!(
        plain(&adoc("Text\n[custom]\n.Title\nMore.\n")),
        "Text\n\nTitle\n\nMore."
    );
}

#[test]
fn a_quote_paragraph_keeps_its_attribution() {
    for text in [
        "[quote, Ada, Notes]\nQuoted words.\n",
        "Before.\n[quote, Ada, Notes]\nQuoted words.\n",
        "[verse, Ada, Notes]\nQuoted words.\n",
        "[quote, Ada, Notes]\n--\nQuoted words.\n--\n",
        "[quote, attribution=Ada, citetitle=\"Notes\"]\nQuoted words.\n",
    ] {
        let document = adoc(text);
        assert!(
            plain(&document).ends_with("Quoted words.\n\n— Ada, Notes"),
            "{text}"
        );
        assert_eq!(count_of(&document, "block quote"), 1, "{text}");
    }
    assert_eq!(plain(&adoc("[quote]\nQuoted words.\n")), "Quoted words.");
}

#[test]
fn a_named_attribution_is_written_before_its_source() {
    for (attributes, credit) in [
        ("attribution=Ada, citetitle=Notes", "Ada, Notes"),
        ("citetitle=Notes, attribution=Ada", "Ada, Notes"),
        ("quote, citetitle=Notes, attribution=Ada", "Ada, Notes"),
        ("quote, Ada, citetitle=Notes", "Ada, Notes"),
        ("quote, citetitle=Notes, Ada", "Ada, Notes"),
        ("quote, attribution=Ada, Notes", "Ada, Notes"),
        ("attribution=Ada, Notes", "Ada, Notes"),
        ("attribution=Ada", "Ada"),
        ("citetitle=Notes", "Notes"),
        ("quote, Ada, Notes, 1843", "Ada, Notes, 1843"),
    ] {
        assert_eq!(
            plain(&adoc(&format!("[{attributes}]\n____\nQuoted.\n____\n"))),
            format!("Quoted.\n\n— {credit}"),
            "{attributes}"
        );
    }
}

#[test]
fn a_quoted_table_value_over_several_lines_stays_in_one_record() {
    for (open, close, separator) in [
        (",===", ",===", ','),
        ("[format=csv]\n|===", "|===", ','),
        ("[format=tsv]\n|===", "|===", '\t'),
        ("[format=csv,separator=;]\n|===", "|===", ';'),
    ] {
        let table = |body: &str| {
            let body = body.replace('~', &separator.to_string());
            plain(&adoc(&format!("{open}\n{body}\n{close}\n")))
        };
        assert_eq!(
            table("x~\"line one\nline two, more\"\ny~z"),
            "x | line one line two, more\ny | z"
        );
        assert_eq!(
            table("\"a\n\n  \"\"b\"\"\nc\" ~\"d\ne\"~f\ny~z~w"),
            "a \"b\" c | d e | f\ny | z | w"
        );
    }
}

#[test]
fn a_table_quote_that_never_closes_ends_with_its_line() {
    for (open, close) in [(",===", ",==="), ("[format=csv]\n|===", "|===")] {
        let table = |body: &str| plain(&adoc(&format!("{open}\n{body}\n{close}\n")));
        assert_eq!(table("a,\"b\nc,d\ne,f"), "a | b\nc | d\ne | f");
        assert_eq!(table("a,\"b\nc,\"d\"\ne,f"), "a | b\nc | d\ne | f");
        assert_eq!(table("a,\"b\nc\",\"d\ne,f,g"), "a | b c | d\ne | f | g");
    }
    assert_eq!(
        plain(&adoc(":===\na:\"b\nc\":d\n:===\n")),
        "a | \"b\nc\" | d"
    );
}

#[test]
fn many_table_values_over_two_lines_stay_in_one_record() {
    let lines = 2_000;
    let body = "y\",\"z\n".repeat(lines);
    let document = adoc(&format!(",===\na,\"x\n{body},===\n"));
    let text = plain(&document);
    assert_eq!(text.lines().count(), 1);
    assert_eq!(text.matches("z y").count(), lines - 1);
}

#[test]
fn an_attribute_line_with_a_setting_is_never_text() {
    let table = "Text\n\na | b | c";
    for between in ["", "// note\n", "\n", ":name: value\n"] {
        let text = format!("Text\n[cols=\"3*\"]\n{between}|===\n|a\n|b\n|c\n|===\n");
        assert_eq!(plain(&adoc(&text)), table, "{between:?}");
    }
    for line in ["[role=lead]", "[role = lead]", "[id=x]", "[title=\"T\"]"] {
        assert_eq!(
            plain(&adoc(&format!("Text\n{line}\nMore.\n"))),
            "Text\n\nMore."
        );
    }
    assert_eq!(
        plain(&adoc("Text\n[mermaid]\ngraph TD\n")),
        "Text\n\ngraph TD"
    );
}

#[test]
fn a_comment_between_an_attribute_line_and_its_block_is_skipped() {
    for comment in ["// note\n", "////\nnote\n////\n"] {
        assert_eq!(
            plain(&adoc(&format!(
                "Text\n[custom]\n{comment}----\ncode\n----\n"
            ))),
            "Text\n\ncode"
        );
    }
}

#[test]
fn an_indented_quote_paragraph_keeps_its_attribution() {
    assert_eq!(
        plain(&adoc("[verse, Carl, Fog]\n  The fog comes.\n")),
        "The fog comes.\n\n— Carl, Fog"
    );
}

#[test]
fn an_attribution_holding_an_equals_sign_is_kept() {
    assert_eq!(
        plain(&adoc("[quote, Ada, https://x.org/?a=b]\nQuoted.\n")),
        "Quoted.\n\n— Ada, https://x.org/?a=b"
    );
}

#[test]
fn a_quote_mark_inside_a_table_value_is_kept() {
    assert_eq!(
        plain(&adoc(
            ",===\nsize,12\" pipe,steel\n\"a \"\"b\"\", c\",\"\",d\n,===\n"
        )),
        "size | 12\" pipe | steel\na \"b\", c |  | d"
    );
}

#[test]
fn a_table_between_exclamation_marks_keeps_its_cells() {
    assert_eq!(plain(&adoc("!===\n!a !b\n!===\n")), "a | b");
}

#[test]
fn a_bare_word_line_belongs_to_whichever_block_follows() {
    for (block, expected) in [
        ("== Heading\n", "Heading"),
        ("* item\n", "• item"),
        ("image::a.png[Chart]\n", "[image: Chart]"),
        ("[[anchor]]\nMore.\n", "More."),
        (".Title\n", "Title"),
        ("----\ncode\n----\n", "code"),
        ("[NOTE]\nMind it.\n", "Note: Mind it."),
    ] {
        assert_eq!(
            plain(&adoc(&format!("Text\n[custom]\n{block}"))),
            format!("Text\n\n{expected}")
        );
    }
}

#[test]
fn a_line_naming_a_paragraph_style_ends_the_paragraph() {
    for style in [
        "source", "listing", "stem", "ditaa", "quote", "TIP", "#id", "%step",
    ] {
        let text = plain(&adoc(&format!("Text\n[{style}]\nx + y\n")));
        assert!(text.starts_with("Text\n\n"), "{style}: {text}");
        assert!(text.ends_with("x + y"), "{style}: {text}");
        assert!(!text.contains('['), "{style}: {text}");
    }
}

#[test]
fn text_before_the_first_cell_separator_of_a_table_is_kept() {
    for (table, expected) in [
        (
            "|===\nName |Qty\n\n|nut |4\n|bolt |9\n|===\n",
            "|===\n|Name |Qty\n\n|nut |4\n|bolt |9\n|===\n",
        ),
        ("|===\nfoo |bar\n|===\n", "|===\n|foo |bar\n|===\n"),
        (
            "[separator=;]\n|===\nfirst line\nsecond line\n|===\n",
            "|===\n|first line second line\n|===\n",
        ),
        (
            "|===\nfoo\n|a |b\n|c |d\n|===\n",
            "[cols=\"1*\"]\n|===\n|foo\n|a |b\n|c |d\n|===\n",
        ),
        (
            "|===\nfoo\n\n|a |b\n|===\n",
            "[cols=\"1*\"]\n|===\n|foo\n|a |b\n|===\n",
        ),
        (
            "|===\nfoo\nbar |baz\n|c |d\n|===\n",
            "|===\n|foo bar |baz\n|c |d\n|===\n",
        ),
        (
            "|===\nfoo\n\nbar |baz\n|c |d\n|===\n",
            "|===\n|foo bar |baz\n|c |d\n|===\n",
        ),
        (
            "|===\nfoo\n2+|wide\n|===\n",
            "[cols=\"1*\"]\n|===\n|foo\n2+|wide\n|===\n",
        ),
        ("|===\na |b\ns |t\n|===\n", "|===\n|a |b s |t\n|===\n"),
        (
            "|===\n|a |b\nc |d\n|e |f\n|===\n",
            "|===\n|a |b c |d\n|e |f\n|===\n",
        ),
        ("|===\n2+ |x\n|c |d\n|===\n", "|===\n|2+ |x\n|c |d\n|===\n"),
        (
            "|===\na \\| b\n|c |d\n|===\n",
            "[cols=\"1*\"]\n|===\n|a \\| b\n|c |d\n|===\n",
        ),
    ] {
        assert_eq!(markdown(&adoc(table)), markdown(&adoc(expected)), "{table}");
    }
}

#[test]
fn a_comment_or_directive_line_before_the_first_cell_is_not_a_cell() {
    let expected = markdown(&adoc("|===\n|a |b\n|c |d\n|===\n"));
    for line in [
        "// a comment",
        "ifdef::flag[]",
        "include::rows.adoc[]",
        "// a comment\n",
    ] {
        let table = format!("|===\n{line}\n|a |b\n|c |d\n|===\n");
        assert_eq!(markdown(&adoc(&table)), expected, "{line}");
    }
}
