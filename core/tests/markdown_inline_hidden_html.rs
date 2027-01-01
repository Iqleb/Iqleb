use crate::common::rich::text;
use iqleb_core::rich_content::{
    read_docx, read_markdown, write_docx, write_markdown, write_plain_text, Document, DocumentBlock,
};

const HIDDEN_ELEMENTS: [&str; 4] = ["script", "style", "template", "head"];

fn texts(document: &Document) -> Vec<String> {
    let mut texts = Vec::new();
    for block in &document.sections[0].blocks {
        match block {
            DocumentBlock::Paragraph(paragraph) => texts.push(text(paragraph)),
            DocumentBlock::Table(table) => {
                for cell in table.rows.iter().flat_map(|row| &row.cells) {
                    texts.extend(cell.paragraphs.iter().map(text));
                }
            }
            _ => {}
        }
    }
    texts
}

fn model(source: &str) -> Vec<String> {
    texts(&read_markdown(source).expect("markdown reads").document)
}

fn lines(output: &str) -> Vec<String> {
    output
        .lines()
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect()
}

fn assert_every_output(source: &str, expected: &[&str]) {
    let document = read_markdown(source).expect("markdown reads").document;
    let directory = tempfile::tempdir().expect("tempdir");
    let path = directory.path().join("out.docx");
    write_docx(&document, &path).expect("docx writes");
    let docx = texts(&read_docx(&path).expect("docx reads").document);
    let plain = lines(&write_plain_text(&document).expect("plain text writes").text);
    let markdown = lines(&write_markdown(&document).expect("markdown writes").markdown);
    for (name, actual) in [
        ("docx", docx),
        ("plain text", plain),
        ("markdown", markdown),
    ] {
        assert_eq!(actual, expected, "{name} for {source:?}");
    }
}

#[test]
fn inline_hidden_elements_are_omitted_in_every_output() {
    for tag in HIDDEN_ELEMENTS {
        assert_every_output(
            &format!("Hello <{tag}>body</{tag}> world\n"),
            &["Hello world"],
        );
    }
}

#[test]
fn the_issue_reproduction_converts_to_clean_text() {
    assert_every_output(
        "Hello <script>var x = 1;</script> world\n\n<style>p{color:red}</style>\n\nText <style>b{}</style> more\n",
        &["Hello world", "Text more"],
    );
}

#[test]
fn whitespace_around_an_omitted_element_collapses_to_one_space() {
    for (source, expected) in [
        ("Hello <script>x</script> world", "Hello world"),
        ("Hello<script>x</script> world", "Hello world"),
        ("Hello <script>x</script>world", "Hello world"),
        ("Hello<script>x</script>world", "Helloworld"),
        ("Hello  <script>x</script>  world", "Hello world"),
        ("Hello <script>x</script>", "Hello"),
        ("<script>x</script> world", "world"),
        ("a <style>x</style> b <script>y</script> c", "a b c"),
    ] {
        assert_eq!(model(source), [expected], "{source:?}");
    }
}

#[test]
fn hidden_element_content_ignores_markup_and_nested_tags() {
    for (source, expected) in [
        ("a <script>x *y* `z` <b>w</b> [l](u)</script> b", "a b"),
        ("a <script>x ~~y~~ z</script> b", "a b"),
        ("a <style>x ![i](u) y</style> b", "a b"),
        ("a <template><b>x</b> <i>y</i></template> b", "a b"),
        ("a <script>x<br>y</script> b", "a b"),
        ("a <script>x</div></script> b", "a b"),
        ("a <style>x\nsecond line</style> b", "a b"),
    ] {
        assert_eq!(model(source), [expected], "{source:?}");
    }
}

#[test]
fn an_unterminated_inline_element_hides_only_its_own_block() {
    assert_eq!(model("a <script>x\n\nb\n"), ["a", "b"]);
    assert_eq!(model("a <script>x\nstill hidden\n\nb\n"), ["a", "b"]);
    assert_eq!(model("# a <style>x\n\nb\n"), ["a", "b"]);
    assert_eq!(
        model("a <template>x\n\n- b\n- c <head>y\n- d\n\ne\n"),
        ["a", "b", "c", "d", "e"]
    );
}

#[test]
fn an_unterminated_inline_element_does_not_leak_across_table_cells() {
    assert_eq!(
        model("| h1 | h2 |\n| --- | --- |\n| a <script>x | b |\n| c | d <style>y |\n\nafter\n"),
        ["h1", "h2", "a", "b", "c", "d", "after"]
    );
}

#[test]
fn an_unterminated_inline_element_does_not_leak_across_list_items() {
    assert_eq!(
        model("- a <script>x\n- b\n  - c <style>y\n  - d\n- e\n"),
        ["a", "b", "c", "d", "e"]
    );
}

#[test]
fn hidden_element_tags_in_code_are_kept() {
    assert_eq!(
        model("a `<script>x</script>` b"),
        ["a <script>x</script> b"]
    );
    assert_eq!(model("a `<script>` b"), ["a <script> b"]);
    assert_eq!(
        model("```\n<script>x</script>\n```\n\nafter <style>y</style> end\n"),
        ["<script>x</script>", "after end"]
    );
    assert_eq!(model("a <script>`x`</script> `<style>` b"), ["a <style> b"]);
}

#[test]
fn documents_without_inline_hidden_elements_are_unchanged() {
    assert_eq!(model("a <b>bold</b> <span>x</span> b"), ["a bold x b"]);
    assert_eq!(model("a <!-- c --> b"), ["a  b"]);
    assert_eq!(model("a<br>b <ul><li>x</li></ul> c"), ["a\nb x c"]);
}

#[test]
fn math_and_footnote_references_inside_hidden_elements_are_omitted() {
    for tag in HIDDEN_ELEMENTS {
        for body in ["$SECRET$", "$$ SECRET $$", "note[^1] SECRET"] {
            let source = format!("a <{tag}>{body}</{tag}> b\n\n[^1]: text\n");
            let texts = model(&source);
            assert_eq!(texts[0], "a b", "{source:?}");
            assert_every_output(&format!("a <{tag}>{body}</{tag}> b\n"), &["a b"]);
        }
    }
}

#[test]
fn math_outside_hidden_elements_is_unchanged() {
    assert_eq!(model("a $x$ b <b>$y$</b> c"), ["a $x$ b $y$ c"]);
    assert_eq!(model("a $$ z $$ b"), ["a $$ z $$ b"]);
}

#[test]
fn a_self_closing_hidden_tag_hides_the_rest_of_its_block() {
    assert_eq!(model("a <script/> b\n\nc\n"), ["a", "c"]);
}
