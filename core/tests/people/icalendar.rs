use super::support::{crlf, rows};
use serde_json::json;

fn calendar() -> String {
    crlf(&[
        "BEGIN:VCALENDAR",
        "VERSION:2.0",
        "BEGIN:VTIMEZONE",
        "TZID:Europe/Paris",
        "END:VTIMEZONE",
        "BEGIN:VEVENT",
        "UID:e1",
        "DTSTART;TZID=Europe/Paris:20260115T090000",
        "DTEND;TZID=Europe/Paris:20260115T100000",
        "SUMMARY:Team\\, sync",
        "LOCATION:Room 1",
        "DESCRIPTION:Line one\\nLine two",
        "STATUS:CONFIRMED",
        "RRULE:FREQ=WEEKLY;BYDAY=TH",
        "ATTENDEE;CN=A:mailto:a@x.org",
        "ATTENDEE:mailto:b@y.org",
        "BEGIN:VALARM",
        "TRIGGER:-PT15M",
        "SUMMARY:alarm text",
        "END:VALARM",
        "END:VEVENT",
        "BEGIN:VEVENT",
        "UID:e1",
        "RECURRENCE-ID;TZID=Europe/Paris:20260122T090000",
        "DTSTART:20260122T110000Z",
        "SUMMARY:Moved",
        "END:VEVENT",
        "BEGIN:VTODO",
        "UID:t1",
        "SUMMARY:Write",
        "DUE;VALUE=DATE:20260201",
        "END:VTODO",
        "BEGIN:VJOURNAL",
        "UID:j1",
        "SUMMARY:Diary",
        "DTSTART;VALUE=DATE:20260105",
        "END:VJOURNAL",
        "END:VCALENDAR",
    ])
}

#[test]
fn events_are_the_default_table_and_keep_local_time_and_tzid() {
    let dir = tempfile::tempdir().unwrap();
    let rows = rows(dir.path(), "a.ics", calendar(), None).unwrap();
    assert_eq!(rows.len(), 2);
    let event = &rows[0];
    assert_eq!(event["uid"], "e1");
    assert_eq!(event["summary"], "Team, sync");
    assert_eq!(event["start"], "2026-01-15T09:00:00");
    assert_eq!(event["start_tzid"], "Europe/Paris");
    assert_eq!(event["end"], "2026-01-15T10:00:00");
    assert_eq!(event["end_tzid"], "Europe/Paris");
    assert_eq!(event["location"], "Room 1");
    assert_eq!(event["description"], "Line one\nLine two");
    assert_eq!(event["status"], "CONFIRMED");
    assert_eq!(event["recurrence_rule"], "FREQ=WEEKLY;BYDAY=TH");
    assert_eq!(event["attendees"], json!(["a@x.org", "b@y.org"]));
    assert_eq!(event["recurrence_id"], json!(null));
}

#[test]
fn a_recurrence_override_is_its_own_row_linked_by_uid_and_recurrence_id() {
    let dir = tempfile::tempdir().unwrap();
    let rows = rows(dir.path(), "b.ics", calendar(), None).unwrap();
    let moved = &rows[1];
    assert_eq!(moved["uid"], "e1");
    assert_eq!(moved["recurrence_id"], "20260122T090000");
    assert_eq!(moved["start"], "2026-01-22T11:00:00Z");
    assert_eq!(moved["start_tzid"], json!(null));
    assert_eq!(moved["summary"], "Moved");
}

#[test]
fn todos_and_journals_are_chosen_by_name() {
    let dir = tempfile::tempdir().unwrap();
    let todos = rows(dir.path(), "c.ics", calendar(), Some("todos")).unwrap();
    assert_eq!(todos.len(), 1);
    assert_eq!(todos[0]["uid"], "t1");
    assert_eq!(todos[0]["end"], "2026-02-01");
    let journals = rows(dir.path(), "d.ics", calendar(), Some("journals")).unwrap();
    assert_eq!(journals[0]["summary"], "Diary");
    assert_eq!(journals[0]["start"], "2026-01-05");
}

#[test]
fn an_unknown_table_name_lists_what_the_calendar_holds() {
    let dir = tempfile::tempdir().unwrap();
    let error = rows(dir.path(), "e.ics", calendar(), Some("nope"))
        .unwrap_err()
        .to_string();
    assert!(error.contains("'nope'"), "{error}");
    assert!(error.contains("events, todos, journals"), "{error}");
}

#[test]
fn a_value_that_is_not_a_basic_date_time_is_kept_as_written() {
    let dir = tempfile::tempdir().unwrap();
    let text = crlf(&[
        "BEGIN:VCALENDAR",
        "BEGIN:VEVENT",
        "UID:x",
        "DTSTART:tomorrow",
        "DURATION:PT1H",
        "END:VEVENT",
        "END:VCALENDAR",
    ]);
    let rows = rows(dir.path(), "f.ics", text, None).unwrap();
    assert_eq!(rows[0]["start"], "tomorrow");
    assert_eq!(rows[0]["duration"], "PT1H");
}

fn notes(
    name: &str,
    text: String,
    table: Option<&str>,
    fail_on_loss: bool,
) -> Result<String, String> {
    let dir = tempfile::tempdir().unwrap();
    let input = crate::common::write_file(dir.path(), name, text);
    let options = iqleb_core::ConvertOptions {
        to: iqleb_core::OutputFormat::Csv,
        sheet: table.map(|table| table.parse().unwrap()),
        fail_on_loss,
        ..Default::default()
    };
    iqleb_core::convert(&input, &dir.path().join("out.csv"), &options, |_| {})
        .map(|report| report.notes.join("\n"))
        .map_err(|error| error.to_string())
}

#[test]
fn a_property_without_a_column_is_kept_in_the_other_column() {
    let dir = tempfile::tempdir().unwrap();
    let text = crlf(&[
        "BEGIN:VCALENDAR",
        "BEGIN:VEVENT",
        "UID:1",
        "DTSTART:20260105T090000Z",
        "DTEND:20260105T091500Z",
        "DUE:20260106T090000Z",
        "RRULE:FREQ=WEEKLY",
        "EXDATE;TZID=Europe/Paris:20260112T090000",
        "EXDATE:20260119T090000Z",
        "ORGANIZER;CN=Boss:mailto:boss@example.com",
        "CATEGORIES:Work,Team\\, core",
        "SUMMARY:Standup",
        "SUMMARY;LANGUAGE=fr:Point",
        "ATTENDEE:mailto:a@x.org",
        "END:VEVENT",
        "BEGIN:VEVENT",
        "UID:2",
        "END:VEVENT",
        "BEGIN:VTODO",
        "UID:3",
        "DUE:20260106T090000Z",
        "PRIORITY:1",
        "END:VTODO",
        "END:VCALENDAR",
    ]);
    let events = rows(dir.path(), "a.ics", &text, None).unwrap();
    assert_eq!(
        events[0]["other"],
        "DUE:20260106T090000Z\n\
         EXDATE;TZID=Europe/Paris:20260112T090000\n\
         EXDATE:20260119T090000Z\n\
         ORGANIZER;CN=Boss:mailto:boss@example.com\n\
         CATEGORIES:Work,Team\\, core\n\
         SUMMARY;LANGUAGE=fr:Point"
    );
    assert_eq!(events[0]["summary"], "Standup");
    assert_eq!(events[1]["other"], json!(null));
    let todos = rows(dir.path(), "b.ics", &text, Some("todos")).unwrap();
    assert_eq!(todos[0]["other"], "PRIORITY:1");
}

#[test]
fn nested_components_of_the_table_are_counted_as_a_loss() {
    let text = crlf(&[
        "BEGIN:VCALENDAR",
        "BEGIN:VTIMEZONE",
        "TZID:Europe/Paris",
        "BEGIN:STANDARD",
        "END:STANDARD",
        "END:VTIMEZONE",
        "BEGIN:VEVENT",
        "UID:1",
        "BEGIN:VALARM",
        "ACTION:DISPLAY",
        "END:VALARM",
        "begin:valarm",
        "end:valarm",
        "BEGIN:PARTICIPANT",
        "BEGIN:VLOCATION",
        "END:VLOCATION",
        "END:PARTICIPANT",
        "END:VEVENT",
        "BEGIN:VTODO",
        "UID:2",
        "BEGIN:VALARM",
        "END:VALARM",
        "END:VTODO",
        "BEGIN:VJOURNAL",
        "UID:3",
        "END:VJOURNAL",
        "BEGIN:VFREEBUSY",
        "END:VFREEBUSY",
        "END:VCALENDAR",
    ]);
    let events = notes("a.ics", text.clone(), None, false).unwrap();
    assert!(
        events.contains("Left out 5 calendar parts that have no column: PARTICIPANT, VALARM, VFREEBUSY and 1 more"),
        "{events}"
    );
    let todos = notes("a.ics", text.clone(), Some("todos"), false).unwrap();
    assert!(todos.contains("Left out 2 calendar parts"), "{todos}");
    let refused = notes("a.ics", text, None, true).unwrap_err();
    assert!(refused.contains("calendarPartsDropped"), "{refused}");
}

#[test]
fn a_time_zone_and_the_other_tables_are_not_a_loss() {
    let text = crlf(&[
        "BEGIN:VCALENDAR",
        "BEGIN:VTIMEZONE",
        "BEGIN:DAYLIGHT",
        "END:DAYLIGHT",
        "END:VTIMEZONE",
        "BEGIN:VEVENT",
        "UID:1",
        "END:VEVENT",
        "BEGIN:VTODO",
        "UID:2",
        "END:VTODO",
        "END:VCALENDAR",
    ]);
    let found = notes("a.ics", text, Some("events"), true).unwrap();
    assert!(!found.contains("Left out"), "{found}");
}

#[test]
fn a_nested_component_is_counted_however_its_line_is_written() {
    let calendar = |lines: &[&str]| {
        let mut all = vec!["BEGIN:VCALENDAR", "BEGIN:VEVENT", "UID:1"];
        all.extend(lines);
        all.extend(["END:VEVENT", "END:VCALENDAR"]);
        crlf(&all)
    };
    let alarm = calendar(&["BEG", " IN: VALARM", "END:VALARM"]);
    for text in [
        alarm.clone(),
        alarm.replace("\r\n", "\n"),
        format!("\u{feff}{alarm}"),
    ] {
        let found = notes("a.ics", text, None, false).unwrap();
        assert!(
            found.contains("Left out 1 calendar part that has no column: VALARM"),
            "{found}"
        );
    }
    let quoted = calendar(&[
        "DESCRIPTION:see",
        "  BEGIN:VALARM",
        "COMMENT;ENCODING=QUOTED-PRINTABLE:a=",
        "BEGIN:VALARM",
    ]);
    let found = notes("a.ics", quoted, None, true).unwrap();
    assert!(!found.contains("Left out"), "{found}");
}

#[test]
fn a_calendar_property_named_like_a_contact_photo_keeps_its_value() {
    let dir = tempfile::tempdir().unwrap();
    let text = crlf(&[
        "BEGIN:VCALENDAR",
        "BEGIN:VEVENT",
        "UID:1",
        "PHOTO:abc",
        "item1.KEY;X=1:secret",
        "END:VEVENT",
        "END:VCALENDAR",
    ]);
    let events = rows(dir.path(), "a.ics", text, None).unwrap();
    assert_eq!(events[0]["other"], "PHOTO:abc\nitem1.KEY;X=1:secret");
}
