use super::{read_file_within, TextClippingReadError};
use crate::read::guard::Budget;

#[test]
fn an_rtf_flavor_past_the_memory_budget_is_refused_like_an_rtf_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("note.textClipping");
    let paragraphs = "A line of text\\par\n".repeat(20_000);
    let plist = format!(
        "<?xml version=\"1.0\"?><plist version=\"1.0\"><dict><key>UTI-Data</key><dict>\
         <key>public.rtf</key><string>{{\\rtf1 {paragraphs}}}</string></dict></dict></plist>"
    );
    std::fs::write(&path, plist).unwrap();
    let budget = Budget::new(&path, 64 * 1024);
    let error = match read_file_within(&path, &budget) {
        Err(TextClippingReadError::Memory(error)) => error,
        other => panic!("{:?}", other.map(|_| ())),
    };
    assert_eq!(error.kind(), "needs-memory");
    assert!(error.to_string().contains("RTF document"), "{error}");
}
