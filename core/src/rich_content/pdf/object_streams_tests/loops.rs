use super::support::*;
use super::*;
use crate::document_security::CancellationToken;
use std::time::{Duration, Instant};

fn many_members(count: u32) -> Vec<u8> {
    let (members, entries) = extra_members(100, count);
    assemble(
        "Hello",
        &object_stream(OBJECT_STREAM, &members, true),
        &entries,
        true,
        "",
    )
}

fn take(data: &[u8], limits: &ProcessingLimits, control: &WorkControl) -> (SafetyCode, Duration) {
    let started = Instant::now();
    let error = parse_pdf(data, limits, control).err();
    (
        error.map_or(SafetyCode::Malformed, |error| error.code()),
        started.elapsed(),
    )
}

fn cancelled() -> WorkControl {
    let token = CancellationToken::new();
    token.cancel();
    WorkControl::without_deadline(token)
}

fn code_of<T>(result: Result<T, SafetyError>) -> SafetyCode {
    result.err().expect("the step is refused").code()
}

#[test]
fn every_object_stream_step_stops_on_its_own_when_the_conversion_is_cancelled() {
    let data = many_members(2_000);
    let live = WorkControl::default();
    let limits = ProcessingLimits::default().pdf;
    let mut budget = PdfBudget::new(limits, &live);
    let objects = scan_objects(&data, &mut budget, &live).expect("scans");
    let stop = cancelled();
    let mut stopped = PdfBudget::new(limits, &stop);
    assert_eq!(
        code_of(decode_object_streams(
            &objects,
            data.len() as u64,
            &mut stopped,
            &stop
        )),
        SafetyCode::Cancelled
    );
    let streams =
        decode_object_streams(&objects, data.len() as u64, &mut budget, &live).expect("decodes");
    assert_eq!(
        code_of(check_xref_streams(&objects, &streams, &mut stopped, &stop)),
        SafetyCode::Cancelled
    );
    let mut table = objects;
    assert_eq!(
        code_of(join_object_streams(&mut table, &streams, &stop)),
        SafetyCode::Cancelled
    );
}

#[test]
fn joining_members_that_are_all_superseded_still_stops_when_cancelled() {
    let mut data = b"%PDF-1.5\n".to_vec();
    data.extend_from_slice(&object_stream(OBJECT_STREAM, &tree_members(), false));
    for (number, body) in tree_members() {
        data.extend_from_slice(format!("{number} 0 obj\n{body}\nendobj\n").as_bytes());
    }
    let live = WorkControl::default();
    let limits = ProcessingLimits::default().pdf;
    let mut budget = PdfBudget::new(limits, &live);
    let objects = scan_objects(&data, &mut budget, &live).expect("scans");
    let streams =
        decode_object_streams(&objects, data.len() as u64, &mut budget, &live).expect("decodes");
    let mut table = objects;
    assert_eq!(
        code_of(join_object_streams(&mut table, &streams, &cancelled())),
        SafetyCode::Cancelled
    );
}

#[test]
fn a_cancelled_conversion_is_refused_as_cancelled() {
    let data = many_members(2_000);
    let (code, _) = take(&data, &ProcessingLimits::default(), &cancelled());
    assert_eq!(code, SafetyCode::Cancelled);
}

#[test]
fn many_members_and_entries_parse_in_linear_time() {
    let mut elapsed = Vec::new();
    for count in [10_000u32, 40_000] {
        let data = many_members(count);
        let control = WorkControl::with_timeout(CancellationToken::new(), Duration::from_secs(20));
        let (code, took) = take(&data, &ProcessingLimits::default(), &control);
        assert_ne!(code, SafetyCode::TimedOut, "{count}");
        elapsed.push(took);
    }
    assert!(
        elapsed[1] < elapsed[0] * 12 + Duration::from_millis(200),
        "{elapsed:?}"
    );
}

fn deep_pages() -> Vec<u8> {
    let mut data = b"%PDF-1.4\n1 0 obj\n<< /Type /Catalog /Pages 100 0 R >>\nendobj\n".to_vec();
    for node in 100..120u32 {
        let parent = if node == 100 {
            String::new()
        } else {
            format!("/Parent {} 0 R", node - 1)
        };
        let kids = if node == 119 {
            (200..300)
                .map(|page| format!("{page} 0 R"))
                .collect::<Vec<_>>()
                .join(" ")
        } else {
            format!("{} 0 R", node + 1)
        };
        data.extend_from_slice(
            format!(
                "{node} 0 obj\n<< /Type /Pages {parent} /Kids [{kids}] /Count 100 >>\nendobj\n"
            )
            .as_bytes(),
        );
    }
    for page in 200..300u32 {
        data.extend_from_slice(
            format!("{page} 0 obj\n<< /Type /Page /Parent 119 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 5 0 R >> >> /Contents 4 0 R >>\nendobj\n").as_bytes(),
        );
    }
    data.extend_from_slice(&content_stream_object(4, "Hello"));
    data.extend_from_slice(b"5 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>\nendobj\nxref\n0 1\n0000000000 65535 f \ntrailer\n<< /Size 300 /Root 1 0 R >>\nstartxref\n0\n%%EOF\n");
    data
}

#[test]
fn the_ancestors_of_many_pages_are_resolved_once_not_once_per_page() {
    let data = deep_pages();
    let mut limits = ProcessingLimits::default();
    limits.pdf.max_reference_traversals = 700;
    document_text(&data, &limits).expect("each ancestor is resolved once");
    limits.pdf.max_reference_traversals = 100;
    assert_eq!(
        document_text(&data, &limits).unwrap_err().code(),
        SafetyCode::LimitExceeded
    );
}

fn shared_resources(pages: u32, text: &str) -> Vec<u8> {
    let padding = format!("({})", "x".repeat(20_000));
    let resources = format!("<< /Pad {padding} /Font << /F1 5 0 R >> >>");
    let mut data = b"%PDF-1.5\n".to_vec();
    data.extend_from_slice(&content_stream_object(4, text));
    let mut members = vec![
        (1, "<< /Type /Catalog /Pages 2 0 R >>".to_owned()),
        (
            5,
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
        ),
        (7, resources),
    ];
    let kids: Vec<String> = (0..pages)
        .map(|page| format!("{} 0 R", 1000 + page))
        .collect();
    members.push((
        2,
        format!(
            "<< /Type /Pages /Kids [{}] /Count {pages} >>",
            kids.join(" ")
        ),
    ));
    data.extend_from_slice(&object_stream(OBJECT_STREAM, &members, true));
    for page in 0..pages {
        data.extend_from_slice(
            format!("{} 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources 7 0 R /Contents 4 0 R >>\nendobj\n", 1000 + page).as_bytes(),
        );
    }
    data.extend_from_slice(b"startxref\n0\n%%EOF\n");
    data
}

#[test]
fn a_large_shared_dictionary_is_scanned_once_and_never_remembered_between_conversions() {
    let first = shared_resources(4000, "First text");
    let control = WorkControl::with_timeout(CancellationToken::new(), Duration::from_secs(10));
    let report = parse_pdf(&first, &ProcessingLimits::default(), &control).expect("converts");
    assert_eq!(report.pages, 4000);
    let second = shared_resources(3, "Second text");
    let text = document_text(&second, &ProcessingLimits::default()).expect("converts");
    assert!(text.contains("Second text") && !text.contains("First text"));
}
