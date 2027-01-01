use crate::common::arrow_fixtures::metadata_of;

use iqleb_core::{NoteKind, OutputFormat};

use super::support::{column, convert_file, fixture, label_table, old_file, write, OldFile};

#[test]
fn value_and_variable_labels_travel_as_column_metadata_and_the_data_keeps_its_codes() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("labelled.dta");
    std::fs::copy(fixture("labelled_118_le.dta"), &input).unwrap();
    let (arrow, report) = convert_file(&input, OutputFormat::Arrow).unwrap();
    let sex = metadata_of(&arrow, "sex");
    assert_eq!(
        sex["iqleb.stata.value_labels"],
        r#"{"0":"male","1":"female"}"#
    );
    assert_eq!(sex["iqleb.stata.variable_label"], "Sex of person");
    assert_eq!(sex["iqleb.stata.storage_type"], "byte");
    let score = metadata_of(&arrow, "score");
    assert!(!score.contains_key("iqleb.stata.value_labels"));
    assert!(!score.contains_key("iqleb.stata.variable_label"));
    assert_eq!(score["iqleb.stata.storage_type"], "double");
    let note = report
        .note_details
        .iter()
        .find(|detail| detail.kind == NoteKind::StatisticalFileReport)
        .unwrap();
    assert_eq!(note.columns, ["grade", "sex"]);
    let text = report.notes.join("\n");
    assert!(text.contains("variable labels on 1 column"), "{text}");
    assert!(text.contains("value labels on 2 columns"), "{text}");
}

#[test]
fn a_label_for_an_extended_missing_value_is_keyed_by_its_name() {
    let dir = tempfile::tempdir().unwrap();
    let mut file = OldFile {
        labels: label_table(
            false,
            "yesno",
            &[(1, "yes"), (2, "no"), (2_147_483_622, "refused")],
        ),
        ..old_file(
            vec![column(251, "answer", "%8.0g", "yesno")],
            vec![vec![1], vec![2], vec![102]],
        )
    };
    let input = write(dir.path(), "answers.dta", &file.bytes());
    let (arrow, _) = convert_file(&input, OutputFormat::Arrow).unwrap();
    assert_eq!(
        metadata_of(&arrow, "answer")["iqleb.stata.value_labels"],
        r#"{"1":"yes","2":"no",".a":"refused"}"#
    );
    file.big_endian = true;
    file.labels = label_table(
        true,
        "yesno",
        &[(1, "yes"), (2, "no"), (2_147_483_622, "refused")],
    );
    let input = write(dir.path(), "answers_be.dta", &file.bytes());
    let (arrow, _) = convert_file(&input, OutputFormat::Arrow).unwrap();
    assert_eq!(
        metadata_of(&arrow, "answer")["iqleb.stata.value_labels"],
        r#"{"1":"yes","2":"no",".a":"refused"}"#
    );
}

#[test]
fn a_label_table_that_overruns_its_section_is_refused_by_name() {
    let dir = tempfile::tempdir().unwrap();
    let mut labels = label_table(false, "yesno", &[(1, "yes")]);
    let at = labels.len() - 6;
    labels.truncate(at);
    let file = OldFile {
        labels,
        ..old_file(vec![column(251, "answer", "%8.0g", "yesno")], vec![vec![1]])
    };
    let input = write(dir.path(), "damaged.dta", &file.bytes());
    let message = super::support::refusal(&input);
    assert!(
        message.contains("the value label section is damaged"),
        "{message}"
    );
}
