use super::{read_notebook_bytes, MAX_NESTING};
use crate::document_security::{CancellationToken, WorkControl};

const MINIMAL: &[u8] =
    br##"{"nbformat":4,"nbformat_minor":5,"metadata":{},"cells":[{"cell_type":"raw","source":"x"}]}"##;

#[test]
fn a_cancelled_read_stops_before_converting() {
    let token = CancellationToken::new();
    token.cancel();
    let error = read_notebook_bytes(MINIMAL, &WorkControl::without_deadline(token))
        .expect_err("a cancelled read must stop");
    assert_eq!(error.code().as_str(), "cancelled");
}

#[test]
fn nesting_beyond_the_limit_is_refused_before_parsing() {
    let depth = MAX_NESTING + 1;
    let hostile = format!("{}{}", "[".repeat(depth), "]".repeat(depth));
    let error = read_notebook_bytes(hostile.as_bytes(), &WorkControl::default())
        .expect_err("deep nesting must be refused");
    assert_eq!(error.code().as_str(), "limit-exceeded");
}
