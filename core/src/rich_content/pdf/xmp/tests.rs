use std::time::Instant;

use crate::document_security::CancellationToken;

use super::*;

const PACKET: &[u8] = b"<x:xmpmeta xmlns:x=\"adobe:ns:meta/\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\"><dc:title>Unit Title</dc:title></x:xmpmeta>";

#[test]
fn a_live_control_reads_the_title() {
    let title = parse_title(PACKET, &WorkControl::default()).unwrap();

    assert_eq!(title.as_deref(), Some("Unit Title"));
}

#[test]
fn a_cancelled_control_stops_the_xml_validation_of_a_packet() {
    let token = CancellationToken::new();
    token.cancel();

    let error = parse_title(PACKET, &WorkControl::without_deadline(token)).unwrap_err();

    assert_eq!(error.code(), SafetyCode::Cancelled);
}

#[test]
fn an_expired_control_stops_the_xml_validation_of_a_packet() {
    let control = WorkControl::new(CancellationToken::new(), Some(Instant::now()));

    let error = parse_title(PACKET, &control).unwrap_err();

    assert_eq!(error.code(), SafetyCode::TimedOut);
}
