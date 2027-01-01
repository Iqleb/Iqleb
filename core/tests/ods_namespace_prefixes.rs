use crate::common::ods_book::stored;
use crate::common::options::options_for;
use iqleb_core::{convert, OutputFormat};
use std::path::{Path, PathBuf};

const FOREIGN: &str = "urn:example:foreign";

const DECLARATIONS: &str = r#"xmlns:{o}="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:{t}="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:{x}="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:{s}="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:{d}="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0""#;

const DOCUMENT: &str = r#"<?xml version="1.0" encoding="UTF-8"?><{o}:document-content DECLARATIONS {o}:version="1.2"><{o}:automatic-styles><{s}:style {s}:name="hidden" {s}:family="table"><{s}:table-properties {t}:display="false"/></{s}:style></{o}:automatic-styles><{o}:body><{o}:spreadsheet>
<{t}:table {t}:name="Data">
<{t}:table-row><{t}:table-cell {o}:value-type="string"><{x}:p>text</{x}:p></{t}:table-cell><{t}:table-cell {o}:value-type="string"><{x}:p>number</{x}:p></{t}:table-cell><{t}:table-cell {o}:value-type="string"><{x}:p>flag</{x}:p></{t}:table-cell><{t}:table-cell {o}:value-type="string"><{x}:p>when</{x}:p></{t}:table-cell><{t}:table-cell {o}:value-type="string"><{x}:p>note</{x}:p></{t}:table-cell></{t}:table-row>
<{t}:table-row {t}:number-rows-repeated="2"><{t}:table-cell {o}:value-type="string"><{x}:p>a<{x}:s {x}:c="2"/>b<{x}:tab/>c<{x}:line-break/>d</{x}:p><{x}:p>second</{x}:p></{t}:table-cell><{t}:table-cell {o}:value-type="float" {o}:value="1.5"><{x}:p>1.5</{x}:p></{t}:table-cell><{t}:table-cell {o}:value-type="boolean" {o}:boolean-value="1"><{x}:p>TRUE</{x}:p></{t}:table-cell><{t}:table-cell {o}:value-type="date" {o}:date-value="2024-03-05"><{x}:p>x</{x}:p></{t}:table-cell><{t}:table-cell {o}:value-type="string"><{o}:annotation><{x}:p>hidden note</{x}:p></{o}:annotation><{d}:frame><{d}:text-box><{x}:p>in a shape</{x}:p></{d}:text-box></{d}:frame><{x}:p>kept</{x}:p></{t}:table-cell></{t}:table-row>
<{t}:table-row><{t}:table-cell {t}:number-columns-spanned="2" {o}:value-type="string"><{x}:p>wide</{x}:p></{t}:table-cell><{t}:covered-table-cell {o}:value-type="string" {o}:string-value="covered"/><{t}:table-cell {t}:number-columns-repeated="2"/></{t}:table-row>
</{t}:table>
<{t}:table {t}:name="Aside" {t}:style-name="hidden"><{t}:table-row><{t}:table-cell {o}:value-type="string"><{x}:p>h</{x}:p></{t}:table-cell></{t}:table-row><{t}:table-row><{t}:table-cell {o}:value-type="string"><{x}:p>v</{x}:p></{t}:table-cell></{t}:table-row></{t}:table>
</{o}:spreadsheet></{o}:body></{o}:document-content>"#;

const EXPECTED: &str = "{\"text\":\"a  b\\tc\\nd\\nsecond\",\"number\":\"1.5\",\"flag\":true,\"when\":\"2024-03-05\",\"note\":\"kept\"}\n{\"text\":\"a  b\\tc\\nd\\nsecond\",\"number\":\"1.5\",\"flag\":true,\"when\":\"2024-03-05\",\"note\":\"kept\"}\n{\"text\":\"wide\",\"number\":\"covered\",\"flag\":null,\"when\":null,\"note\":null}\n";

#[derive(Clone, Copy)]
struct Prefixes {
    office: &'static str,
    table: &'static str,
    text: &'static str,
    style: &'static str,
    draw: &'static str,
}

const STANDARD: Prefixes = Prefixes {
    office: "office",
    table: "table",
    text: "text",
    style: "style",
    draw: "draw",
};

fn render(prefixes: Prefixes, template: &str) -> String {
    template
        .replace("DECLARATIONS", DECLARATIONS)
        .replace("{o}", prefixes.office)
        .replace("{t}", prefixes.table)
        .replace("{x}", prefixes.text)
        .replace("{s}", prefixes.style)
        .replace("{d}", prefixes.draw)
}

fn output(book: &Path, to: OutputFormat, extension: &str) -> Result<String, String> {
    let target = book.with_extension(extension);
    let options = options_for(to);
    convert(book, &target, &options, |_| {}).map_err(|error| error.to_string())?;
    Ok(std::fs::read_to_string(target).unwrap())
}

fn jsonl(book: &Path) -> Result<String, String> {
    output(book, OutputFormat::Jsonl, "jsonl")
}

fn listed(book: &Path) -> Vec<(String, bool)> {
    iqleb_core::sheets(book)
        .unwrap()
        .into_iter()
        .map(|sheet| (sheet.name, sheet.hidden))
        .collect()
}

fn expected_sheets() -> Vec<(String, bool)> {
    vec![("Data".into(), false), ("Aside".into(), true)]
}

fn assert_reads_as_expected(content: &str) {
    let dir = tempfile::tempdir().unwrap();
    let book = stored(dir.path(), "book.ods", content);
    assert_eq!(listed(&book), expected_sheets());
    assert_eq!(jsonl(&book).unwrap(), EXPECTED);
}

fn assert_reads_like_standard(prefixes: Prefixes) {
    assert_reads_as_expected(&render(prefixes, DOCUMENT));
}

#[test]
fn standard_prefixes_read_as_before() {
    assert_reads_like_standard(STANDARD);
}

#[test]
fn a_renamed_table_prefix_lists_and_reads_the_sheets() {
    assert_reads_like_standard(Prefixes {
        table: "t",
        ..STANDARD
    });
}

#[test]
fn a_renamed_office_prefix_reads_every_cell() {
    assert_reads_like_standard(Prefixes {
        office: "o",
        ..STANDARD
    });
}

#[test]
fn a_renamed_text_prefix_reads_paragraphs_spaces_tabs_and_breaks() {
    assert_reads_like_standard(renamed_text());
}

#[test]
fn a_renamed_style_prefix_keeps_the_hidden_sheet_hidden() {
    assert_reads_like_standard(Prefixes {
        style: "st",
        ..STANDARD
    });
}

#[test]
fn a_renamed_draw_prefix_still_skips_shape_text() {
    assert_reads_like_standard(Prefixes {
        draw: "dw",
        ..STANDARD
    });
}

#[test]
fn every_prefix_renamed_at_once_reads_like_the_standard_file() {
    assert_reads_like_standard(Prefixes {
        office: "o",
        table: "t",
        text: "x",
        style: "st",
        draw: "dw",
    });
}

#[test]
fn prefixes_that_swap_the_standard_names_are_resolved_by_namespace() {
    assert_reads_like_standard(Prefixes {
        office: "table",
        table: "office",
        ..STANDARD
    });
}

#[test]
fn a_default_table_namespace_beside_the_standard_prefixes_is_resolved() {
    let content = render(STANDARD, DOCUMENT)
        .replace("<table:", "<")
        .replace("</table:", "</")
        .replace(
            "<office:document-content ",
            "<office:document-content xmlns=\"urn:oasis:names:tc:opendocument:xmlns:table:1.0\" ",
        );
    assert_reads_as_expected(&content);
}

#[test]
fn a_standard_prefix_bound_to_a_foreign_namespace_at_the_root_is_not_read() {
    let dir = tempfile::tempdir().unwrap();
    let content = render(STANDARD, DOCUMENT).replace(
        "xmlns:style=\"urn:oasis:names:tc:opendocument:xmlns:style:1.0\"",
        &format!("xmlns:style=\"{FOREIGN}\""),
    );
    let book = stored(dir.path(), "book.ods", &content);
    assert_eq!(
        listed(&book),
        vec![("Data".to_string(), false), ("Aside".to_string(), false)]
    );
    assert_eq!(jsonl(&book).unwrap(), EXPECTED);
}

#[test]
fn a_look_alike_attribute_bound_to_a_foreign_namespace_is_not_read() {
    let dir = tempfile::tempdir().unwrap();
    let content = render(STANDARD, DOCUMENT)
        .replace(
            "<office:document-content ",
            "<office:document-content xmlns:o2=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" ",
        )
        .replace(
            "<table:table-cell office:value-type=\"float\" office:value=\"1.5\">",
            &format!(
                "<table:table-cell xmlns:office=\"{FOREIGN}\" office:value=\"999\" o2:value-type=\"float\" o2:value=\"1.5\">"
            ),
        );
    let book = stored(dir.path(), "book.ods", &content);
    assert_eq!(jsonl(&book).unwrap(), EXPECTED);
}

#[test]
fn a_default_office_namespace_is_resolved() {
    let content = render(
        Prefixes {
            office: "o",
            ..STANDARD
        },
        DOCUMENT,
    )
    .replace("<o:", "<")
    .replace("</o:", "</")
    .replace(
        "<document-content ",
        "<document-content xmlns=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" ",
    );
    assert_reads_as_expected(&content);
}

#[test]
fn a_prefix_redeclared_inside_the_document_is_resolved_where_it_is_in_scope() {
    let redeclared = "xmlns:t=\"urn:oasis:names:tc:opendocument:xmlns:table:1.0\"";
    let mut content = render(
        Prefixes {
            table: "t",
            ..STANDARD
        },
        DOCUMENT,
    )
    .replace(
        " xmlns:t=\"urn:oasis:names:tc:opendocument:xmlns:table:1.0\"",
        "",
    )
    .replace("<t:table ", &format!("<t:table {redeclared} "))
    .replace(
        "<style:table-properties",
        &format!("<style:table-properties {redeclared}"),
    );
    content = content.replace("<style:style ", &format!("<style:style {redeclared} "));
    assert_reads_as_expected(&content);
}

#[test]
fn look_alike_prefixes_bound_to_a_foreign_namespace_are_not_table_content() {
    let foreign = format!(
        "<table:table-cell xmlns:table=\"{FOREIGN}\"/><table:table-row xmlns:table=\"{FOREIGN}\" xmlns:office=\"{FOREIGN}\"><table:table-cell office:value-type=\"float\" office:value=\"999\"><text:p>ghost</text:p></table:table-cell></table:table-row><table:table xmlns:table=\"{FOREIGN}\" table:name=\"Ghost\"><table:table-row><table:table-cell/></table:table-row></table:table>"
    );
    let content = render(STANDARD, DOCUMENT)
        .replacen("</table:table>", &format!("{foreign}</table:table>"), 1)
        .replacen(
            "<text:p>second</text:p>",
            &format!("<text:p xmlns:text=\"{FOREIGN}\">ghost</text:p><text:p>second</text:p>"),
            1,
        );
    assert_reads_as_expected(&content);
}

#[test]
fn a_foreign_element_on_a_renamed_prefix_is_not_table_content() {
    let foreign = format!(
        "<t:table-row xmlns:t=\"{FOREIGN}\"><t:table-cell/></t:table-row><t:table xmlns:t=\"{FOREIGN}\" t:name=\"Ghost\"><t:table-row><t:table-cell/></t:table-row></t:table>"
    );
    let content = render(
        Prefixes {
            table: "t",
            ..STANDARD
        },
        DOCUMENT,
    )
    .replacen("</t:table>", &format!("{foreign}</t:table>"), 1);
    assert_reads_as_expected(&content);
}

#[test]
fn attribute_prefixes_are_resolved_independently_of_the_element_prefix() {
    let content = render(STANDARD, DOCUMENT)
        .replace(
            "xmlns:table=\"urn:oasis:names:tc:opendocument:xmlns:table:1.0\"",
            "xmlns:table=\"urn:oasis:names:tc:opendocument:xmlns:table:1.0\" xmlns:a=\"urn:oasis:names:tc:opendocument:xmlns:table:1.0\"",
        )
        .replace("table:name=", "a:name=")
        .replace("table:number-rows-repeated=", "a:number-rows-repeated=")
        .replace("table:style-name=", "a:style-name=");
    assert_reads_as_expected(&content);
}

#[test]
fn single_quoted_attribute_values_with_double_quotes_survive_the_rewrite() {
    let dir = tempfile::tempdir().unwrap();
    let content = render(
        Prefixes {
            table: "t",
            ..STANDARD
        },
        DOCUMENT,
    )
    .replace("t:name=\"Data\"", "t:name='Da\"ta'");
    let book = stored(dir.path(), "book.ods", &content);
    assert_eq!(
        listed(&book),
        vec![("Da\"ta".into(), false), ("Aside".into(), true)]
    );
}

#[test]
fn indented_files_with_renamed_prefixes_read_like_the_standard_file() {
    let content = render(
        Prefixes {
            table: "t",
            text: "x",
            ..STANDARD
        },
        &DOCUMENT.replace("><", ">\n  <"),
    );
    assert_reads_as_expected(&content);
}

fn issue_book(dir: &Path, name: &str, o: &str, t: &str, x: &str) -> PathBuf {
    let content = format!(
        "<?xml version=\"1.0\"?><{o}:document-content xmlns:{o}=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:{t}=\"urn:oasis:names:tc:opendocument:xmlns:table:1.0\" xmlns:{x}=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\"><{o}:body><{o}:spreadsheet><{t}:table {t}:name=\"S\"><{t}:table-row><{t}:table-cell {o}:value-type=\"string\"><{x}:p>a</{x}:p></{t}:table-cell></{t}:table-row><{t}:table-row><{t}:table-cell {o}:value-type=\"float\" {o}:value=\"1\"><{x}:p>1</{x}:p></{t}:table-cell></{t}:table-row></{t}:table></{o}:spreadsheet></{o}:body></{o}:document-content>"
    );
    stored(dir, name, &content)
}

#[test]
fn the_reported_files_convert_to_the_same_table_as_the_standard_one() {
    let dir = tempfile::tempdir().unwrap();
    for (name, o, t, x) in [
        ("std.ods", "office", "table", "text"),
        ("tableprefix.ods", "office", "t", "text"),
        ("officeprefix.ods", "o", "table", "text"),
        ("textprefix.ods", "office", "table", "x"),
    ] {
        let book = issue_book(dir.path(), name, o, t, x);
        assert_eq!(listed(&book), vec![("S".to_string(), false)], "{name}");
        assert_eq!(
            output(&book, OutputFormat::Csv, "csv").unwrap(),
            "a\n1\n",
            "{name}"
        );
    }
}

#[test]
fn an_unrelated_foreign_namespace_inside_a_paragraph_is_read_as_before() {
    let content = render(STANDARD, DOCUMENT).replace(
        "<text:p>kept</text:p>",
        "<text:p>ke<ext:b xmlns:ext=\"urn:example:other\">p</ext:b>t</text:p>",
    );
    assert_reads_as_expected(&content);
}

fn declarations(scope: &str, count: usize) -> String {
    (0..count)
        .map(|index| format!(" xmlns:{scope}{index}=\"urn:example:{index}\""))
        .collect()
}

fn nested_declarations(prefixes: Prefixes, levels: &[usize]) -> String {
    let (open, close) = levels.iter().enumerate().fold(
        (String::new(), String::new()),
        |(open, close), (level, count)| {
            (
                format!("{open}<b{}>", declarations(&format!("s{level}_"), *count)),
                format!("</b>{close}"),
            )
        },
    );
    let text = prefixes.text;
    render(prefixes, DOCUMENT).replace(
        &format!("<{text}:p>kept</{text}:p>"),
        &format!("<{text}:p>ke{open}p{close}t</{text}:p>"),
    )
}

#[test]
fn unprefixed_and_undeclared_prefix_elements_inside_a_paragraph_are_read_as_before() {
    let content = render(renamed_text(), DOCUMENT)
        .replace("<x:p>kept</x:p>", "<x:p>ke<b>p</b><nope:i>t</nope:i></x:p>");
    assert_reads_as_expected(&content);
}

#[test]
fn declarations_within_the_binding_budget_are_resolved_where_they_nest() {
    assert_reads_as_expected(&nested_declarations(renamed_text(), &[100, 100]));
}

#[test]
fn declarations_nested_past_the_binding_budget_leave_a_standard_file_unrewritten() {
    assert_reads_as_expected(&nested_declarations(STANDARD, &[255, 255, 255]));
}

#[test]
fn declarations_nested_past_the_binding_budget_leave_a_renamed_file_unrewritten() {
    let dir = tempfile::tempdir().unwrap();
    let book = stored(
        dir.path(),
        "book.ods",
        nested_declarations(renamed_text(), &[255, 255, 255]),
    );
    assert_ne!(jsonl(&book).as_deref(), Ok(EXPECTED));
}

fn renamed_text() -> Prefixes {
    Prefixes {
        text: "x",
        ..STANDARD
    }
}

#[test]
fn exactly_the_binding_budget_in_scope_is_still_resolved_by_namespace() {
    assert_reads_as_expected(&nested_declarations(renamed_text(), &[251]));
}

#[test]
fn one_binding_past_the_budget_is_left_unrewritten() {
    let dir = tempfile::tempdir().unwrap();
    let book = stored(
        dir.path(),
        "book.ods",
        nested_declarations(renamed_text(), &[252]),
    );
    assert_ne!(jsonl(&book).as_deref(), Ok(EXPECTED));
}

#[test]
fn sibling_declarations_are_released_at_their_end_tags() {
    let siblings: String = (0..300)
        .map(|index| format!("<b xmlns:s{index}=\"urn:example:{index}\"></b>"))
        .collect();
    let content = render(renamed_text(), DOCUMENT)
        .replace("<x:p>kept</x:p>", &format!("<x:p>ke{siblings}pt</x:p>"));
    assert_reads_as_expected(&content);
}
