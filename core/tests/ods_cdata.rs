use crate::common::ods_book::{jsonl, ods_with_body};

fn one_column(cells: &[&str]) -> String {
    let rows: String = cells
        .iter()
        .map(|cell| {
            format!(
                "<table:table-row><table:table-cell office:value-type=\"string\"><text:p>{cell}</text:p></table:table-cell></table:table-row>"
            )
        })
        .collect();
    format!("<table:table table:name=\"T\">{rows}</table:table>")
}

fn values(cells: &[&str]) -> String {
    let dir = tempfile::tempdir().unwrap();
    let book = ods_with_body(dir.path(), &one_column(cells));
    jsonl(&book).unwrap()
}

#[test]
fn cdata_text_cells_keep_their_character_data() {
    let out = values(&[
        "h",
        "<![CDATA[cd <x> & y]]>",
        "a<![CDATA[<b>]]>c",
        "<![CDATA[]]>",
        "plain",
    ]);
    assert_eq!(
        out,
        "{\"h\":\"cd <x> & y\"}\n{\"h\":\"a<b>c\"}\n{\"h\":null}\n{\"h\":\"plain\"}\n"
    );
}

#[test]
fn cdata_in_a_header_cell_names_the_column() {
    let out = values(&["<![CDATA[<h> & 1]]>", "v"]);
    assert_eq!(out, "{\"<h> & 1\":\"v\"}\n");
}

#[test]
fn cdata_sections_and_text_concatenate_in_document_order() {
    let out = values(&[
        "h",
        "a<![CDATA[1]]>b<![CDATA[2]]><![CDATA[3]]>c",
        "<![CDATA[&amp; ]] ]>]]>&amp;",
        "<![CDATA[x\ny\tz]]>",
    ]);
    assert_eq!(
        out,
        "{\"h\":\"a1b23c\"}\n{\"h\":\"&amp; ]] ]>&\"}\n{\"h\":\"x\\ny\\tz\"}\n"
    );
}

#[test]
fn cdata_keeps_paragraph_joining_and_text_children() {
    let out = values(&[
        "h",
        "<![CDATA[a]]></text:p><text:p><![CDATA[b]]>",
        "<![CDATA[a]]><text:s text:c=\"2\"/><![CDATA[b]]><text:tab/><![CDATA[c]]><text:line-break/><![CDATA[d]]>",
        "<text:span><![CDATA[s<]]></text:span><text:a><![CDATA[>l]]></text:a>",
    ]);
    assert_eq!(
        out,
        "{\"h\":\"a\\nb\"}\n{\"h\":\"a  b\\tc\\nd\"}\n{\"h\":\"s<>l\"}\n"
    );
}

#[test]
fn cdata_in_repeated_and_covered_cells_repeats() {
    let body = "<table:table table:name=\"T\"><table:table-row><table:table-cell office:value-type=\"string\"><text:p>h</text:p></table:table-cell><table:table-cell office:value-type=\"string\"><text:p>g</text:p></table:table-cell><table:table-cell office:value-type=\"string\"><text:p>i</text:p></table:table-cell></table:table-row><table:table-row table:number-rows-repeated=\"2\"><table:table-cell office:value-type=\"string\" table:number-columns-repeated=\"2\"><text:p><![CDATA[<r>]]></text:p></table:table-cell><table:covered-table-cell office:value-type=\"string\"><text:p><![CDATA[<c>]]></text:p></table:covered-table-cell></table:table-row></table:table>";
    let dir = tempfile::tempdir().unwrap();
    let book = ods_with_body(dir.path(), body);
    let out = jsonl(&book).unwrap();
    let row = "{\"h\":\"<r>\",\"g\":\"<r>\",\"i\":\"<c>\"}\n";
    assert_eq!(out, format!("{row}{row}"));
}

#[test]
fn a_typed_value_or_string_value_attribute_still_wins_over_cdata() {
    let head = |name: &str| {
        format!("<table:table-cell office:value-type=\"string\"><text:p>{name}</text:p></table:table-cell>")
    };
    let body = format!(
        "<table:table table:name=\"T\"><table:table-row>{}{}{}</table:table-row><table:table-row><table:table-cell office:value-type=\"float\" office:value=\"1\"><text:p><![CDATA[shown]]></text:p></table:table-cell><table:table-cell office:value-type=\"string\" office:string-value=\"attr\"><text:p><![CDATA[shown]]></text:p></table:table-cell><table:table-cell office:value-type=\"string\"><text:p><![CDATA[x]]></text:p></table:table-cell></table:table-row></table:table>"
        , head("h"), head("h2"), head("h3")
    );
    let dir = tempfile::tempdir().unwrap();
    let book = ods_with_body(dir.path(), &body);
    assert_eq!(
        jsonl(&book).unwrap(),
        "{\"h\":1,\"h2\":\"attr\",\"h3\":\"x\"}\n"
    );
}

#[test]
fn cdata_keeps_its_spaces_and_leaves_shape_text_out() {
    let out = values(&[
        "h",
        "<![CDATA[ a ]]>",
        "<![CDATA[v]]><draw:frame><draw:text-box><text:p><![CDATA[shape]]></text:p></draw:text-box></draw:frame>",
    ]);
    assert_eq!(out, "{\"h\":\" a \"}\n{\"h\":\"v\"}\n");
}

#[test]
fn cdata_in_a_single_shape_element_is_left_out_and_later_cdata_is_kept() {
    let out = values(&[
        "h",
        "<![CDATA[v]]><draw:custom-shape><text:p><![CDATA[shape]]></text:p></draw:custom-shape><![CDATA[w]]>",
    ]);
    assert_eq!(out, "{\"h\":\"vw\"}\n");
}
