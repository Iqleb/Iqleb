use std::time::{Duration, Instant};

use super::*;
use crate::document_security::CancellationToken;

fn control() -> WorkControl {
    WorkControl::without_deadline(CancellationToken::new())
}

fn pdf() -> Vec<u8> {
    b"%PDF-1.7\n1 0 obj\n<<>>\nendobj\n%%EOF\n".to_vec()
}

#[test]
fn raw_envelope_accepts_a_small_pdf_without_mutating_it() {
    let input = pdf();
    let before = input.clone();

    preflight_pdf(&input, &PdfLimits::default(), &control()).expect("envelope");

    assert_eq!(input, before);
}

#[test]
fn raw_envelope_refuses_size_magic_and_unbounded_trailer_search() {
    let small_limit = PdfLimits {
        max_input_bytes: 4,
        ..PdfLimits::default()
    };
    assert_eq!(
        preflight_pdf(&pdf(), &small_limit, &control())
            .expect_err("size")
            .code(),
        SafetyCode::LimitExceeded
    );
    assert_eq!(
        preflight_pdf(b"not a pdf %%EOF", &PdfLimits::default(), &control())
            .expect_err("magic")
            .code(),
        SafetyCode::Malformed
    );

    let mut far_trailer = pdf();
    far_trailer.extend(std::iter::repeat_n(b'x', PDF_TRAILER_SEARCH_BYTES + 1));
    assert_eq!(
        preflight_pdf(&far_trailer, &PdfLimits::default(), &control())
            .expect_err("tail scan is bounded")
            .code(),
        SafetyCode::Malformed
    );
}

#[test]
fn raw_envelope_obeys_cancel_and_deadline() {
    let cancellation = CancellationToken::new();
    cancellation.cancel();
    assert_eq!(
        preflight_pdf(
            &pdf(),
            &PdfLimits::default(),
            &WorkControl::without_deadline(cancellation),
        )
        .expect_err("cancel")
        .code(),
        SafetyCode::Cancelled
    );

    let expired = Instant::now()
        .checked_sub(Duration::from_secs(1))
        .expect("past instant");
    assert_eq!(
        preflight_pdf(
            &pdf(),
            &PdfLimits::default(),
            &WorkControl::new(CancellationToken::new(), Some(expired)),
        )
        .expect_err("timeout")
        .code(),
        SafetyCode::TimedOut
    );
}

#[test]
fn object_page_retained_and_text_limits_are_independent() {
    let limits = PdfLimits {
        max_objects: 1,
        max_pages: 1,
        max_retained_bytes: 3,
        max_text_bytes: 3,
        ..PdfLimits::default()
    };
    let control = control();
    let mut budget = PdfBudget::new(limits, &control);

    budget.object(3).expect("first object");
    assert_eq!(
        budget.object(0).expect_err("object count").resource(),
        Some("objects")
    );
    budget.page().expect("first page");
    assert_eq!(
        budget.page().expect_err("page count").resource(),
        Some("pages")
    );
    budget.text(3).expect("text");
    assert_eq!(
        budget.text(1).expect_err("text limit").resource(),
        Some("decoded text bytes")
    );

    let retained_limits = PdfLimits {
        max_objects: 2,
        max_retained_bytes: 3,
        ..PdfLimits::default()
    };
    let mut retained = PdfBudget::new(retained_limits, &control);
    retained.object(3).expect("first retained");
    assert_eq!(
        retained.object(1).expect_err("retained bytes").resource(),
        Some("retained parser bytes")
    );
}

#[test]
fn decoded_stream_limits_cover_ratio_per_stream_and_aggregate() {
    let control = control();
    let mut aggregate = PdfBudget::new(
        PdfLimits {
            max_stream_bytes: 100,
            max_all_stream_bytes: 100,
            ..PdfLimits::default()
        },
        &control,
    );
    aggregate
        .decoded_stream_chunk(1, 0, 60)
        .expect("first stream");
    assert_eq!(
        aggregate
            .decoded_stream_chunk(1, 0, 50)
            .expect_err("aggregate stream limit")
            .resource(),
        Some("total decoded stream bytes")
    );

    let mut ratio = PdfBudget::new(
        PdfLimits {
            max_stream_bytes: 128 * MIB,
            ..PdfLimits::default()
        },
        &control,
    );
    assert_eq!(
        ratio
            .decoded_stream_chunk(1, 0, 64 * MIB + 1)
            .expect_err("ratio floor")
            .resource(),
        Some("decoded stream bytes")
    );
}

#[test]
fn chunked_stream_accounting_reserves_before_the_next_append() {
    let control = control();
    let mut budget = PdfBudget::new(
        PdfLimits {
            max_stream_bytes: 64 * MIB + 1,
            max_all_stream_bytes: 3,
            ..PdfLimits::default()
        },
        &control,
    );
    budget
        .decoded_stream_chunk(1, 0, 2)
        .expect("first decoded chunk");
    assert_eq!(
        budget
            .decoded_stream_chunk(1, 2, 2)
            .expect_err("aggregate limit before append")
            .resource(),
        Some("total decoded stream bytes")
    );
}

#[test]
fn reference_guards_restore_state_and_refuse_cycles() {
    let control = control();
    let mut budget = PdfBudget::new(
        PdfLimits {
            max_reference_chain: 1,
            max_reference_traversals: 2,
            ..PdfLimits::default()
        },
        &control,
    );
    let object = PdfObjectRef::new(7, 0);
    let reference = budget.resolve(object).expect("reference");
    assert_eq!(
        budget.resolve(object).expect_err("cycle").code(),
        SafetyCode::Malformed
    );
    assert_eq!(
        budget
            .resolve(PdfObjectRef::new(8, 0))
            .expect_err("depth")
            .resource(),
        Some("reference chain depth")
    );
    drop(reference);
    budget
        .resolve(PdfObjectRef::new(8, 0))
        .expect("guard restored reference chain");
}

#[test]
fn encryption_and_actions_are_classified_before_use() {
    let control = control();
    let budget = PdfBudget::new(PdfLimits::default(), &control);
    assert_eq!(
        budget.encrypted().expect_err("encrypted").code(),
        SafetyCode::Encrypted
    );
    assert_eq!(
        budget
            .external_action(PdfActionKind::JavaScript)
            .expect_err("JavaScript")
            .code(),
        SafetyCode::ActiveContent
    );
}

#[test]
fn cached_bytes_are_capped_leave_headroom_and_survive_a_restore() {
    let limits = PdfLimits {
        max_retained_bytes: 800,
        ..PdfLimits::default()
    };
    let control = control();
    let budget = PdfBudget::new(limits, &control);

    let first = budget.cache_reserve(100).expect("within the cache share");
    assert!(budget.cache_reserve(1).is_none());
    assert_eq!(budget.cached_bytes(), 100);
    drop(first);
    assert_eq!(budget.cached_bytes(), 0);

    let restored = PdfBudget::new(limits, &control);
    let before = restored.snapshot();
    let _again = restored.cache_reserve(40).expect("reserve");
    restored.restore(before);
    assert_eq!(restored.cached_bytes(), 40);

    let mut crowded = PdfBudget::new(limits, &control);
    crowded.retain(501).expect("retain");
    assert!(crowded.cache_reserve(100).is_none());
}

fn near_limit() -> (WorkControl, PdfLimits) {
    (
        control(),
        PdfLimits {
            max_retained_bytes: 800,
            max_objects: 100,
            ..PdfLimits::default()
        },
    )
}

#[test]
fn the_cache_is_dropped_before_retained_bytes_refuse_and_only_retained_bytes_refuse() {
    let (control, limits) = near_limit();
    let mut budget = PdfBudget::new(limits, &control);
    let kept = budget.cache_reserve(100).expect("reserve");
    budget.retain(700).expect("fits beside the cache");
    assert_eq!(budget.cached_bytes(), 100);
    let generation = budget.cache_generation();

    budget
        .retain(100)
        .expect("the exact limit converts once the cache is dropped");
    assert_eq!(budget.cached_bytes(), 0);
    assert_eq!(budget.cache_generation(), generation + 1);
    assert_eq!(
        budget.retain(1).expect_err("one more refuses").resource(),
        Some("retained parser bytes")
    );

    let fresh = budget.cache_reserve(10);
    assert!(fresh.is_none());
    drop(kept);
    assert_eq!(budget.cached_bytes(), 0);
}

#[test]
fn objects_drop_the_cache_the_same_way() {
    let (control, limits) = near_limit();
    let mut budget = PdfBudget::new(limits, &control);
    let _cache = budget.cache_reserve(100).expect("reserve");
    budget.object(700).expect("fits beside the cache");
    budget.object(100).expect("the exact limit converts");
    assert_eq!(budget.cached_bytes(), 0);
    assert_eq!(
        budget.object(1).expect_err("one more refuses").resource(),
        Some("retained parser bytes")
    );
}

#[test]
fn a_guard_from_before_the_cache_was_dropped_releases_nothing() {
    let (control, limits) = near_limit();
    let mut budget = PdfBudget::new(limits, &control);
    let stale = budget.cache_reserve(100).expect("reserve");
    let held = budget.retain_scoped(701).expect("drops the cache");
    assert_eq!(budget.cached_bytes(), 0);
    drop(held);
    let fresh = budget.cache_reserve(50).expect("reserve again");
    drop(stale);
    assert_eq!(budget.cached_bytes(), 50);
    drop(fresh);
    assert_eq!(budget.cached_bytes(), 0);
}

#[test]
fn a_refusal_with_nothing_cached_leaves_the_cache_generation_alone() {
    let (control, limits) = near_limit();
    let mut budget = PdfBudget::new(limits, &control);
    assert!(budget.retain(801).is_err());
    assert_eq!(budget.cache_generation(), 0);
}

#[test]
fn a_restore_after_the_cache_was_dropped_keeps_the_new_generation() {
    let (control, limits) = near_limit();
    let mut budget = PdfBudget::new(limits, &control);
    let snapshot = budget.snapshot();
    let stale = budget.cache_reserve(100).expect("reserve");
    budget.retain(701).expect("drops the cache");
    assert_eq!(budget.cached_bytes(), 0);
    let generation = budget.cache_generation();

    budget.restore(snapshot);
    assert_eq!(budget.cache_generation(), generation);
    let fresh = budget.cache_reserve(50).expect("reserve again");
    drop(stale);
    assert_eq!(budget.cached_bytes(), 50);
    drop(fresh);
    assert_eq!(budget.cached_bytes(), 0);
}
