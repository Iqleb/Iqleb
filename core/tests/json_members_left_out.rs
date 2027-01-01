use iqleb_core::{convert, ConvertOptions, ConvertReport, NoteKind, OutputFormat};

fn converted(text: &str) -> ConvertReport {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("api.json");
    std::fs::write(&input, text).unwrap();
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        fail_on_loss: true,
        ..ConvertOptions::default()
    };
    convert(&input, &input.with_extension("csv"), &options, |_| {}).unwrap()
}

fn members_left_out(report: &ConvertReport) -> Vec<(String, Option<u64>)> {
    let notes = report.notes.iter().zip(&report.note_details);
    notes
        .filter(|(_, detail)| detail.kind == NoteKind::JsonMembersLeftOut)
        .map(|(note, detail)| (note.clone(), detail.count))
        .collect()
}

#[test]
fn the_members_beside_the_list_are_named_and_still_pass_fail_on_loss() {
    let report = converted(r#"{"version":3,"owner":"x","tags":["a","b"],"rows":[{"a":1}]}"#);
    assert_eq!(
        members_left_out(&report),
        [(
            "3 other members of the top-level JSON object were not converted ('version', 'owner', 'tags').".to_string(),
            Some(3)
        )]
    );
    let report = converted(r#"{"rows":[{"a":1}],"meta":{"k":1}}"#);
    assert_eq!(
        members_left_out(&report),
        [(
            "1 other member of the top-level JSON object was not converted ('meta').".to_string(),
            Some(1)
        )]
    );
}

#[test]
fn a_list_alone_or_beside_nothing_of_value_adds_no_note() {
    for text in [
        r#"{"rows":[{"a":1}]}"#,
        r#"{"next":null,"none":[],"rows":[{"a":1}]}"#,
        r#"[{"a":1}]"#,
    ] {
        assert_eq!(members_left_out(&converted(text)), [], "{text}");
    }
}

#[test]
fn only_the_first_twelve_members_are_named() {
    let members: Vec<String> = (1..=14).map(|i| format!(r#""m{i}":{i}"#)).collect();
    let report = converted(&format!(r#"{{{},"rows":[{{"a":1}}]}}"#, members.join(",")));
    let (note, count) = members_left_out(&report).remove(0);
    assert_eq!(count, Some(14));
    assert!(note.ends_with("'m12', and 2 more)."), "{note}");
}
