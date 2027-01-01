use iqleb_core::{NoteKind, OutputFormat, SheetSelector};

use super::support::{character, convert_member, library, numeric, text, write, Member};

fn two_members() -> Vec<u8> {
    library(&[
        Member {
            name: "FIRST",
            variables: vec![numeric("x", 8)],
            rows: vec![
                vec![vec![0x41, 0x10, 0, 0, 0, 0, 0, 0]],
                vec![vec![0x41, 0x20, 0, 0, 0, 0, 0, 0]],
            ],
        },
        Member {
            name: "SECOND",
            variables: vec![character("y", 6)],
            rows: vec![
                vec![text("a", 6)],
                vec![text("bcd", 6)],
                vec![text("e f", 6)],
            ],
        },
    ])
}

fn csv_of_member(selector: Option<SheetSelector>) -> Result<String, String> {
    let dir = tempfile::tempdir().unwrap();
    let input = write(dir.path(), "two.xpt", &two_members());
    convert_member(&input, OutputFormat::Csv, selector)
        .map(|(output, _)| std::fs::read_to_string(output).unwrap())
        .map_err(|error| error.to_string())
}

#[test]
fn the_first_member_is_read_by_default_and_ends_before_the_next_header() {
    assert_eq!(csv_of_member(None).unwrap(), "x\n1.0\n2.0\n");
}

#[test]
fn a_member_is_chosen_by_name_without_regard_to_case_or_by_position() {
    for selector in [
        SheetSelector::Name("SECOND".into()),
        SheetSelector::Name("second".into()),
        SheetSelector::Index(1),
    ] {
        let label = format!("{selector:?}");
        let csv = csv_of_member(Some(selector)).unwrap();
        assert_eq!(csv, "y\na\nbcd\ne f\n", "{label}");
    }
}

#[test]
fn an_unknown_member_lists_the_members_that_exist() {
    let message = csv_of_member(Some(SheetSelector::Name("THIRD".into()))).unwrap_err();
    assert!(message.contains("THIRD"), "{message}");
    assert!(
        message.contains("FIRST") && message.contains("SECOND"),
        "{message}"
    );
    let message = csv_of_member(Some(SheetSelector::Index(5))).unwrap_err();
    assert!(message.contains('5'), "{message}");
}

#[test]
fn the_members_are_listed_as_visible_tables() {
    let dir = tempfile::tempdir().unwrap();
    let input = write(dir.path(), "two.xpt", &two_members());
    assert_eq!(
        iqleb_core::sheet_names(&input).unwrap(),
        ["FIRST", "SECOND"]
    );
    let sheets = iqleb_core::sheets(&input).unwrap();
    assert_eq!(sheets.len(), 2);
    assert!(sheets.iter().all(|sheet| !sheet.hidden));
}

#[test]
fn blank_rows_inside_the_final_padding_are_not_rows_but_interior_ones_are() {
    let blank = || vec![text("", 10)];
    let rows = vec![vec![text("a", 10)], blank(), vec![text("b", 10)], blank()];
    let dir = tempfile::tempdir().unwrap();
    let bytes = library(&[Member {
        name: "DATA",
        variables: vec![character("t", 10)],
        rows,
    }]);
    let input = write(dir.path(), "blank.xpt", &bytes);
    let (output, report) = convert_member(&input, OutputFormat::Csv, None).unwrap();
    assert_eq!(std::fs::read_to_string(output).unwrap(), "t\na\n\"\"\nb\n");
    assert_eq!(report.rows, 3);
}

#[test]
fn more_members_than_the_limit_are_refused() {
    let member = |_| Member {
        name: "M",
        variables: vec![numeric("x", 8)],
        rows: vec![],
    };
    let members: Vec<Member> = (0..10_001).map(member).collect();
    let dir = tempfile::tempdir().unwrap();
    let input = write(dir.path(), "many.xpt", &library(&members));
    let message = convert_member(&input, OutputFormat::Csv, None)
        .unwrap_err()
        .to_string();
    assert!(message.contains("more than 10000 members"), "{message}");
}

#[test]
fn the_members_left_out_are_counted_only_when_none_is_chosen() {
    let dir = tempfile::tempdir().unwrap();
    let input = write(dir.path(), "two.xpt", &two_members());
    let left_out = |selector| {
        let (_, report) = convert_member(&input, OutputFormat::Csv, selector).unwrap();
        report
            .note_details
            .into_iter()
            .find(|detail| detail.kind == NoteKind::SheetChosen)
            .and_then(|detail| detail.count)
    };
    assert_eq!(left_out(None), Some(1));
    assert_eq!(left_out(Some(SheetSelector::Index(0))), None);
}
