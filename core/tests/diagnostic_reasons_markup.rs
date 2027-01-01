use crate::common::reason_locales::assert_reasons;

use std::collections::BTreeSet;

use iqleb_core::rich_content::{diagnostic_reason_ids, read_markup, MarkupSyntax};

const ADOC_CORPUS: [&str; 6] = [
    include_str!("fixtures/markup/book-chapter.adoc"),
    "[cols=\"2*\"]\n|===\n2+|span |a\n|b |c\n|===\n",
    "link:local.html[x]\n\ninclude::a.adoc[]\n\n++++\nraw\n++++\n\nvideo::a.mp4[]\n",
    "[stem]\n++++\nx\n++++\n\n[mermaid]\n----\ng\n----\n\n<1> note\n",
    "ifdef::x[]\ny\nendif::[]\n\n{attr} :a: b\n\n:b: c\n",
    "'''\n\n[quote]\n____\nq\n____\n\nterm:: def\n\nimage::a.png[x]\n",
];

const RST_CORPUS: [&str; 5] = [
    include_str!("fixtures/markup/python-project-docs.rst"),
    "title =\n==========\n\ntitle -\n----------\n\ntitle ~\n~~~~~~~~~~\n\ntitle ^\n^^^^^^^^^^\n\ntitle \"\n\"\"\"\"\"\"\"\"\"\"\n\ntitle '\n''''''''''\n\ntitle `\n``````````\n",
    "+-----+-----+\n| a   | b   |\n+-----+-----+\n| wide      |\n+-----+-----+\n",
    "`bad <javascript:x>`_ and :math:`y`, 10\\ :sup:`3`\n\n.. uml::\n\n   a -> b\n",
    "----\n\nterm\n    def\n\n:f: v\n\n    quote\n\n.. image:: a.png\n",
];

#[test]
fn every_markup_reason_has_matching_locale_text() {
    let mut seen = BTreeSet::new();
    for source in ADOC_CORPUS {
        let report = read_markup(source, MarkupSyntax::AsciiDoc).expect("AsciiDoc reads");
        assert_reasons(&report.document.diagnostics, &mut seen);
    }
    for source in RST_CORPUS {
        let report = read_markup(source, MarkupSyntax::Rst).expect("reStructuredText reads");
        assert_reasons(&report.document.diagnostics, &mut seen);
    }
    let missing: Vec<_> = diagnostic_reason_ids()
        .into_iter()
        .filter(|id| id.starts_with("markup-"))
        .filter(|id| !seen.contains(*id))
        .collect();
    assert!(missing.is_empty(), "uncovered ids: {missing:?}");
}
