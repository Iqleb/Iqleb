use super::read_fb2_bytes;
use crate::document_security::{CancellationToken, WorkControl, XmlLimits};

#[test]
fn a_cancelled_read_stops_before_converting() {
    let token = CancellationToken::new();
    token.cancel();
    let control = WorkControl::without_deadline(token);
    let error = read_fb2_bytes(
        b"<FictionBook><body><section><p>x</p></section></body></FictionBook>".to_vec(),
        &XmlLimits::default(),
        &control,
    )
    .expect_err("a cancelled read must stop");
    assert_eq!(error.code().as_str(), "cancelled");
}

#[test]
fn the_xml_limits_bound_the_reader() {
    let limits = XmlLimits {
        max_events: 8,
        ..XmlLimits::default()
    };
    let error = read_fb2_bytes(
        b"<FictionBook><body><section><p>a</p><p>b</p><p>c</p></section></body></FictionBook>"
            .to_vec(),
        &limits,
        &WorkControl::default(),
    )
    .expect_err("the event limit must refuse");
    assert_eq!(error.code().as_str(), "limit-exceeded");
}
