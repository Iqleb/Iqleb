use super::support::*;

const SECRET: &str = "SECRET-FILE-CONTENT";

fn write_secret(directory: &std::path::Path) {
    for name in ["other.adoc", "other.rst", "secret.txt", "prog.py"] {
        std::fs::write(directory.join(name), SECRET).unwrap();
    }
}

#[test]
fn asciidoc_includes_and_passthroughs_are_dropped_with_counts() {
    let directory = tempfile::tempdir().unwrap();
    write_secret(directory.path());
    let source = format!(
        "include::{0}/other.adoc[]\n\ntext\n\ninclude::secret.txt[leveloffset=+1]\n\n----\ninclude::{0}/prog.py[]\n----\n\n++++\n<script>alert(1)</script>\n++++\n\nInline +++<b>x</b>+++ and pass:[<i>y</i>] done.\n",
        directory.path().display()
    );
    let document = adoc(&source);
    let output = plain(&document);
    assert!(!output.contains(SECRET), "{output}");
    assert!(!output.contains("script"), "{output}");
    assert_eq!(output, "text\n\nInline  and  done.");
    assert_eq!(count_of(&document, "include directive"), 3);
    assert_eq!(count_of(&document, "raw output block"), 3);
}

#[test]
fn asciidoc_executing_and_media_macros_are_dropped() {
    let document = adoc("video::clip.mp4[]\n\naudio::sound.mp3[]\n\ntoc::[]\n\nkept\n");
    assert_eq!(plain(&document), "kept");
    assert_eq!(count_of(&document, "macro or directive"), 3);
}

#[test]
fn asciidoc_conditionals_are_not_evaluated() {
    let document =
        adoc("ifdef::env-github[]\ninside\nendif::[]\n\nifeval::[{x} > 1]\nbody\nendif::[]\n");
    assert_eq!(plain(&document), "inside\n\nbody");
    assert_eq!(count_of(&document, "conditional directive"), 4);
}

#[test]
fn asciidoc_attribute_references_never_read_the_environment() {
    std::env::set_var("IQLEB_SECRET_PROBE", SECRET);
    let document = adoc("{env-IQLEB_SECRET_PROBE} {sys:echo} {docdir}\n");
    assert!(!plain(&document).contains(SECRET));
    assert_eq!(
        plain(&document),
        "{env-IQLEB_SECRET_PROBE} {sys:echo} {docdir}"
    );
}

#[test]
fn rst_includes_and_raw_blocks_are_dropped_with_counts() {
    let directory = tempfile::tempdir().unwrap();
    write_secret(directory.path());
    let source = format!(
        ".. include:: {0}/other.rst\n\ntext\n\n.. include:: secret.txt\n   :literal:\n\n.. raw:: html\n\n   <script>alert(1)</script>\n\n.. literalinclude:: {0}/prog.py\n\n.. csv-table::\n   :file: {0}/secret.txt\n\nafter\n",
        directory.path().display()
    );
    let document = rst(&source);
    let output = plain(&document);
    assert!(!output.contains(SECRET), "{output}");
    assert!(!output.contains("script"), "{output}");
    assert_eq!(output, "text\n\nafter");
    assert_eq!(count_of(&document, "include directive"), 2);
    assert_eq!(count_of(&document, "raw output block"), 1);
    assert_eq!(count_of(&document, "macro or directive"), 2);
}

#[test]
fn rst_executing_directives_are_dropped_with_their_bodies() {
    let document = rst(".. automodule:: os\n   :members:\n\n.. program-output:: echo hi\n\n.. toctree::\n\n   chapter\n\nkept\n");
    assert_eq!(plain(&document), "kept");
    assert_eq!(count_of(&document, "macro or directive"), 3);
}

#[test]
fn rst_definitions_are_counted_not_applied() {
    let document = rst(".. role:: custom\n\n.. |name| replace:: value\n\n.. meta::\n   :keywords: x\n\nText |name| and :custom:`word`.\n");
    assert_eq!(plain(&document), "Text |name| and word.");
    assert_eq!(count_of(&document, "attribute or definition"), 3);
}

#[test]
fn rst_javascript_targets_are_refused_as_links() {
    let document = rst("Click Bad_.\n\n.. _Bad: javascript:alert(1)\n");
    assert_eq!(plain(&document), "Click Bad.");
    assert_eq!(count_of(&document, "unsafe hyperlink target"), 1);
}
