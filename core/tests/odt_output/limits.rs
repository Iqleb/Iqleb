use super::support::*;
use iqleb_core::rich_content::{write_odt, DocumentBlock, OdtWriteError, MAX_ODT_CONTENT_BYTES};

#[test]
fn a_document_above_the_content_limit_is_refused() {
    let chunk = "x".repeat(1024 * 1024);
    let blocks: Vec<DocumentBlock> = (0..50).map(|_| block(&chunk)).collect();
    match write_odt(&document(blocks), &|| false) {
        Err(OdtWriteError::LimitExceeded { limit, .. }) => {
            assert_eq!(limit, MAX_ODT_CONTENT_BYTES)
        }
        other => panic!("expected a limit refusal, got {:?}", other.map(|_| ())),
    }
}

#[test]
fn a_document_above_the_node_limit_is_refused() {
    let blocks: Vec<DocumentBlock> = (0..460_000).map(|_| block("")).collect();
    match write_odt(&document(blocks), &|| false) {
        Err(OdtWriteError::LimitExceeded { unit, .. }) => assert_eq!(unit, "node"),
        other => panic!("expected a limit refusal, got {:?}", other.map(|_| ())),
    }
}

#[test]
fn a_cancelled_write_stops() {
    let blocks: Vec<DocumentBlock> = (0..10).map(|_| block("x")).collect();
    assert!(matches!(
        write_odt(&document(blocks), &|| true),
        Err(OdtWriteError::Cancelled)
    ));
}
