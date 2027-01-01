use super::support::rows;
use crate::common::options::options_for;
use serde_json::json;

const APPLE_CONTACTS: &[u8] = include_bytes!("fixtures/apple_contacts.vcf");
const GOOGLE_CONTACTS: &[u8] = include_bytes!("fixtures/google_contacts.vcf");
const OUTLOOK_CONTACTS: &[u8] = include_bytes!("fixtures/outlook_contacts.vcf");
const THUNDERBIRD_CONTACTS: &[u8] = include_bytes!("fixtures/thunderbird_contacts.vcf");
const APPLE_CALENDAR: &[u8] = include_bytes!("fixtures/apple_calendar.ics");
const GOOGLE_CALENDAR: &[u8] = include_bytes!("fixtures/google_calendar.ics");
const OUTLOOK_CALENDAR: &[u8] = include_bytes!("fixtures/outlook_calendar.ics");
const THUNDERBIRD_CALENDAR: &[u8] = include_bytes!("fixtures/thunderbird_calendar.ics");

#[test]
fn apple_contacts_keep_arabic_cjk_and_hebrew_names_and_folded_notes() {
    let dir = tempfile::tempdir().unwrap();
    let rows = rows(dir.path(), "apple.vcf", APPLE_CONTACTS, None).unwrap();
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0]["full_name"], "أحمد الحداد");
    assert_eq!(rows[0]["family_name"], "الحداد");
    assert_eq!(rows[0]["organization"], "شركة النور");
    assert_eq!(rows[0]["emails"], json!(["ahmad@example.org"]));
    assert_eq!(rows[0]["telephones"], json!(["+962 79 555 0101"]));
    assert_eq!(
        rows[0]["addresses"],
        json!(["شارع الجامعة 12, عمّان, 11942, الأردن"])
    );
    assert!(rows[0]["note"]
        .as_str()
        .unwrap()
        .starts_with("ملاحظة طويلة جدا للتأكد من أن الطي يعمل بشكل صحيح"));
    assert!(rows[0]["note"].as_str().unwrap().ends_with("\nسطر ثان"));
    assert_eq!(rows[1]["full_name"], "山田 太郎");
    assert_eq!(rows[1]["organization"], "株式会社サンプル; 営業部");
    assert_eq!(rows[1]["urls"], json!(["https://example.jp/"]));
    assert_eq!(rows[2]["full_name"], "דוד כהן");
}

#[test]
fn google_contacts_unfold_inside_multibyte_characters() {
    let dir = tempfile::tempdir().unwrap();
    let rows = rows(dir.path(), "google.vcf", GOOGLE_CONTACTS, None).unwrap();
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0]["full_name"], "דוד כהן");
    assert_eq!(rows[0]["title"], "מנהל");
    assert_eq!(
        rows[0]["note"],
        "שורה ראשונה, עם פסיק\nשורה שנייה ארוכה מאוד כדי שהקובץ ייקפל באמצע מילה בעברית"
    );
    assert_eq!(rows[1]["full_name"], "李小龍");
    assert_eq!(rows[1]["addresses"], json!(["彌敦道 100 號, 九龍, 香港"]));
    assert_eq!(rows[2]["emails"], json!(["a@x.org"]));
}

#[test]
fn outlook_contacts_decode_utf8_and_windows_1252_quoted_printable() {
    let dir = tempfile::tempdir().unwrap();
    let rows = rows(dir.path(), "outlook.vcf", OUTLOOK_CONTACTS, None).unwrap();
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0]["full_name"], "أحمد الحداد");
    assert_eq!(rows[0]["given_name"], "أحمد");
    assert_eq!(rows[0]["organization"], "شركة النور");
    assert_eq!(rows[0]["telephones"], json!(["+962 6 555 0105"]));
    assert_eq!(rows[1]["full_name"], "José Muñoz");
    assert_eq!(rows[1]["family_name"], "Muñoz");
    assert_eq!(rows[2]["family_name"], "山田");
}

#[test]
fn thunderbird_contacts_read_version_4_with_line_feed_endings() {
    let dir = tempfile::tempdir().unwrap();
    let rows = rows(dir.path(), "tb.vcf", THUNDERBIRD_CONTACTS, None).unwrap();
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0]["full_name"], "李小龍");
    assert_eq!(rows[0]["telephones"], json!(["+852 5550 0107"]));
    assert_eq!(rows[1]["full_name"], "أحمد الحداد");
    assert_eq!(rows[2]["family_name"], "כהן");
}

#[test]
fn contact_exports_report_the_photos_they_do_not_carry() {
    let dir = tempfile::tempdir().unwrap();
    for (name, bytes, photos) in [
        ("apple.vcf", APPLE_CONTACTS, 1u64),
        ("google.vcf", GOOGLE_CONTACTS, 1),
        ("outlook.vcf", OUTLOOK_CONTACTS, 1),
        ("tb.vcf", THUNDERBIRD_CONTACTS, 0),
    ] {
        let input = crate::common::write_file(dir.path(), name, bytes);
        let output = dir.path().join(format!("{name}.json"));
        let options = options_for(iqleb_core::OutputFormat::Json);
        let summary = iqleb_core::convert(&input, &output, &options, |_| {}).unwrap();
        let counted: u64 = summary
            .note_details
            .iter()
            .filter(|detail| detail.kind == iqleb_core::NoteKind::EmbeddedBinaryNotCarried)
            .filter_map(|detail| detail.count)
            .sum();
        assert_eq!(counted, photos, "{name}");
    }
}

#[test]
fn apple_calendar_reads_events_overrides_and_todos() {
    let dir = tempfile::tempdir().unwrap();
    let events = rows(dir.path(), "apple.ics", APPLE_CALENDAR, None).unwrap();
    assert_eq!(events.len(), 2);
    assert_eq!(events[0]["summary"], "اجتماع الفريق");
    assert_eq!(events[0]["start"], "2026-01-15T09:00:00");
    assert_eq!(events[0]["start_tzid"], "Asia/Amman");
    assert_eq!(events[0]["location"], "قاعة المؤتمرات, الطابق الثالث");
    assert_eq!(events[0]["attendees"], json!(["ahmad@example.org"]));
    assert_eq!(events[1]["recurrence_id"], "20260122T090000");
    assert_eq!(events[1]["summary"], "اجتماع الفريق (مؤجل)");
    let todos = rows(dir.path(), "apple2.ics", APPLE_CALENDAR, Some("todos")).unwrap();
    assert_eq!(todos[0]["summary"], "اتصل بدار النشر");
    assert_eq!(todos[0]["end"], "2026-02-01");
}

#[test]
fn google_calendar_reads_utc_times_dates_and_hebrew_text() {
    let dir = tempfile::tempdir().unwrap();
    let events = rows(dir.path(), "google.ics", GOOGLE_CALENDAR, None).unwrap();
    assert_eq!(events.len(), 2);
    assert_eq!(events[0]["summary"], "פגישת צוות");
    assert_eq!(events[0]["start"], "2026-01-15T07:00:00Z");
    assert_eq!(events[0]["recurrence_rule"], "FREQ=WEEKLY;BYDAY=TH");
    assert!(events[0]["description"]
        .as_str()
        .unwrap()
        .ends_with("לפני הפגישה\nתודה"));
    assert_eq!(events[0]["attendees"], json!(["david@example.org"]));
    assert_eq!(events[1]["start"], "2026-03-01");
    assert_eq!(
        events[1]["summary"],
        "李小龍紀念日 — 長いタイトルを折りたたみで確認するための予定"
    );
}

#[test]
fn outlook_calendar_keeps_windows_timezone_names_and_japanese_text() {
    let dir = tempfile::tempdir().unwrap();
    let events = rows(dir.path(), "outlook.ics", OUTLOOK_CALENDAR, None).unwrap();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0]["summary"], "四半期レビュー");
    assert_eq!(events[0]["start_tzid"], "Tokyo Standard Time");
    assert_eq!(events[0]["start"], "2026-01-16T15:00:00");
    assert_eq!(events[0]["location"], "東京本社 3階会議室");
    assert_eq!(
        events[0]["description"],
        "四半期レビュー会議の議題：売上\n予算\n人事"
    );
}

#[test]
fn thunderbird_calendar_reads_events_and_todos() {
    let dir = tempfile::tempdir().unwrap();
    let events = rows(dir.path(), "tb.ics", THUNDERBIRD_CALENDAR, None).unwrap();
    assert_eq!(events[0]["summary"], "اجتماع بالعربية");
    assert_eq!(events[0]["start_tzid"], "Asia/Riyadh");
    let todos = rows(dir.path(), "tb2.ics", THUNDERBIRD_CALENDAR, Some("todos")).unwrap();
    assert_eq!(todos[0]["summary"], "כתוב דוח");
}

#[test]
fn every_producer_fixture_is_a_fuzz_seed() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    for (fixture, bytes, target) in [
        ("apple_contacts.vcf", APPLE_CONTACTS, "vcard_read"),
        ("google_contacts.vcf", GOOGLE_CONTACTS, "vcard_read"),
        ("outlook_contacts.vcf", OUTLOOK_CONTACTS, "vcard_read"),
        (
            "thunderbird_contacts.vcf",
            THUNDERBIRD_CONTACTS,
            "vcard_read",
        ),
        ("apple_calendar.ics", APPLE_CALENDAR, "icalendar_read"),
        ("google_calendar.ics", GOOGLE_CALENDAR, "icalendar_read"),
        ("outlook_calendar.ics", OUTLOOK_CALENDAR, "icalendar_read"),
        (
            "thunderbird_calendar.ics",
            THUNDERBIRD_CALENDAR,
            "icalendar_read",
        ),
    ] {
        let seed = root.join("fuzz/corpus").join(target).join(fixture);
        assert_eq!(std::fs::read(&seed).unwrap(), bytes, "{}", seed.display());
    }
}

#[test]
fn a_property_folded_inside_its_parameters_is_unfolded_first() {
    let dir = tempfile::tempdir().unwrap();
    let text = "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:x\r\nATTENDEE;CUTYPE=INDIVIDUAL;ROLE=REQ-PARTICIPANT;PARTSTAT=ACCEPTED;CN=Dav\r\n id;X-NUM-GUESTS=0:mailto:david@example.org\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";
    let events = rows(dir.path(), "fold.ics", text, None).unwrap();
    assert_eq!(events[0]["attendees"], json!(["david@example.org"]));
}
