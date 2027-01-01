use iqleb_core::{NoteKind, OutputFormat};

use super::support::{convert_record, csv_of, fixture, write};

#[test]
fn a_feed_reads_its_item_elements_with_attributes_namespaced_names_and_lists() {
    let csv = csv_of("rss.xml", Some("item"));
    let mut lines = csv.lines();
    assert_eq!(
        lines.next().unwrap(),
        "title,link,guid@isPermaLink,guid,dc:creator,category"
    );
    assert_eq!(
        lines.next().unwrap(),
        "First & foremost,https://example.org/1,false,post-1,Sam,\"[\"\"news\"\",\"\"tech\"\"]\""
    );
    assert_eq!(
        lines.next().unwrap(),
        "Second <post>,https://example.org/2,true,https://example.org/2,Alex,"
    );
    assert_eq!(lines.next(), None);
}

#[test]
fn a_catalog_keeps_nested_lists_attributes_and_mixed_text() {
    let csv = csv_of("catalog.xml", None);
    let expected = std::fs::read_to_string(fixture("catalog.expected.csv")).unwrap();
    assert_eq!(csv, expected);
}

#[test]
fn the_report_counts_lists_mixed_content_and_namespaces() {
    let (_, report) = convert_record(&fixture("catalog.xml"), OutputFormat::Csv, None).unwrap();
    let detail = report
        .note_details
        .iter()
        .find(|detail| detail.kind == NoteKind::StatisticalFileReport)
        .expect("a records report");
    assert_eq!(detail.count, Some(1));
    assert_eq!(detail.columns, vec!["authors/author".to_owned()]);
    assert!(report.rows == 2);

    let (_, report) = convert_record(&fixture("rss.xml"), OutputFormat::Csv, Some("item")).unwrap();
    let note = report.notes.join(" ");
    assert!(note.contains("http://purl.org/dc/elements/1.1/"), "{note}");
    assert!(note.contains("not resolved"), "{note}");
}

#[test]
fn arabic_names_and_text_round_trip_to_csv_and_parquet() {
    let csv = csv_of("arabic.xml", None);
    assert_eq!(csv, "@رقم,اسم,مدينة\n1,أحمد,القاهرة\n2,ليلى,بيروت\n");
    let (output, report) =
        convert_record(&fixture("arabic.xml"), OutputFormat::Parquet, None).unwrap();
    assert_eq!(report.rows, 2);
    assert!(output.metadata().unwrap().len() > 0);
}

#[test]
fn leaf_records_become_a_text_column() {
    let (csv, _) = read("<names><n>Ann</n><n>Bo</n></names>", None);
    assert_eq!(csv, "#text\nAnn\nBo\n");
}

#[test]
fn a_record_nested_in_a_record_of_the_same_name_stays_inside_the_outer_row() {
    let dir = tempfile::tempdir().unwrap();
    let input = write(
        dir.path(),
        "nested.xml",
        "<r><n><v>1</v><n><v>2</v></n></n><n><v>3</v></n></r>",
    );
    let (output, report) = convert_record(&input, OutputFormat::Csv, Some("n")).unwrap();
    assert_eq!(report.rows, 2);
    assert_eq!(std::fs::read_to_string(output).unwrap(), "v,n/v\n1,2\n3,\n");
}

fn read(text: &str, record: Option<&str>) -> (String, String) {
    let dir = tempfile::tempdir().unwrap();
    let input = write(dir.path(), "in.xml", text);
    let (output, report) = convert_record(&input, OutputFormat::Csv, record).unwrap();
    (
        std::fs::read_to_string(output).unwrap(),
        report.notes.join(" "),
    )
}

#[test]
fn values_of_the_root_element_are_counted_and_named_in_the_report() {
    let (csv, note) = read(
        r#"<invoice xmlns:p="urn:p" number="INV77" currency="EUR">due today<line><sku>a</sku></line></invoice>"#,
        None,
    );
    assert_eq!(csv, "sku\na\n");
    assert!(
        note.contains(
            "not in the output: 3 values of the root element 'invoice', @number, @currency, #text"
        ),
        "{note}"
    );
}

#[test]
fn elements_empty_in_every_record_are_counted_and_named_in_the_report() {
    let (csv, note) = read(
        "<i><line><sku>a</sku><admin/><box><lid> </lid></box><note/></line>\
         <line><sku>b</sku><admin></admin><note>n</note></line></i>",
        None,
    );
    assert_eq!(csv, "sku,note\na,\nb,n\n");
    assert!(
        note.contains("empty in every record and not in the output: 2 elements, admin, box/lid"),
        "{note}"
    );
}

#[test]
fn a_file_with_nothing_left_out_reports_nothing_left_out() {
    for (text, record) in [
        (r#"<c xmlns="urn:c"> <r id="1"><a at="x"/></r> </c>"#, None),
        (r#"<list id="1"><list>x</list></list>"#, Some("list")),
        ("<c><r><a><b>1</b></a></r><r><a/></r></c>", None),
        (r#"<c><r><a at="x"/></r><r><a/></r></c>"#, None),
    ] {
        let (_, note) = read(text, record);
        assert!(!note.contains("not in the output"), "{note}");
    }
}

#[test]
fn a_file_with_too_many_empty_elements_reports_a_lower_bound() {
    let empty: String = (0..3_000).map(|n| format!("<e{n}/>")).collect();
    let (_, note) = read(&format!("<c><r><a>1</a>{empty}</r></c>"), None);
    assert!(note.contains("at least 2,048 elements, e0, e1, "), "{note}");
}

#[test]
fn an_element_that_only_holds_empty_elements_is_not_called_empty() {
    let (_, note) = read("<c><r><a>1</a><b><d/></b></r><r><a>1</a><b/></r></c>", None);
    assert!(note.contains(": 1 elements, b/d"), "{note}");
}

#[test]
fn elements_with_attributes_do_not_use_up_the_list_of_empty_elements() {
    let attributes: String = (0..2047)
        .map(|index| format!("<a{index} x=\"1\"/>"))
        .collect();
    let (_, note) = read(
        &format!("<i><line>{attributes}<empty1/><empty2/></line><line><b>1</b></line></i>"),
        None,
    );
    assert!(
        note.contains("empty in every record and not in the output: 2 elements, empty1, empty2"),
        "{note}"
    );
}

#[test]
fn empty_repeated_elements_keep_their_places() {
    let (csv, _) = read(
        r#"<t><row><field name="id">1</field><field name="note"/><field name="city">Oslo</field></row>
        <row><field name=""> </field><field name="x">2</field></row></t>"#,
        None,
    );
    assert_eq!(
        csv,
        r#"field@name,field
"[""id"",""note"",""city""]","[""1"",null,""Oslo""]"
"["""",""x""]","[null,""2""]"
"#
    );
}

#[test]
fn empty_repeated_elements_before_a_value_still_make_a_list() {
    let (csv, _) = read("<t><row><v/><v/></row><row><v>A</v></row><row/></t>", None);
    assert_eq!(csv, "v\n\"[null,null]\"\n\"[\"\"A\"\"]\"\n\"\"\n");
}

#[test]
fn the_report_counts_missing_children_even_when_a_sibling_repeats() {
    let (_, note) = read(
        r#"<t><row><item id="1"><v>A</v><v>B</v></item><item id="2"/><item id="3"><v>C</v></item></row></t>"#,
        None,
    );
    assert!(
        note.contains("missing children or attributes in repeated elements: 1"),
        "{note}"
    );
}

#[test]
fn missing_repeated_children_flag_only_the_affected_columns_and_refuse_strict_output() {
    let dir = tempfile::tempdir().unwrap();
    let input = write(
        dir.path(),
        "in.xml",
        r#"<t><row><item id="1"><v>A</v><unused/></item><item id="2"/><item id="3"><v>C</v></item></row></t>"#,
    );
    let (_, report) = convert_record(&input, OutputFormat::Jsonl, None).unwrap();
    let loss = report
        .note_details
        .iter()
        .find(|detail| detail.kind == NoteKind::ValueDetailLost)
        .unwrap();
    assert_eq!(loss.columns, ["item/v"]);
    assert_eq!(loss.count, Some(1));
    let output = dir.path().join("out.jsonl");
    let options = iqleb_core::ConvertOptions {
        to: OutputFormat::Jsonl,
        fail_on_loss: true,
        ..Default::default()
    };
    let error = iqleb_core::convert(&input, &output, &options, |_| {}).unwrap_err();
    assert_eq!(error.kind(), "fidelity-loss");
    assert!(!output.exists());
}
