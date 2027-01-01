use crate::common::options::options_for;
use iqleb_core::OutputFormat;

use super::support::*;

#[test]
fn a_cb7_converts_to_the_same_pages_as_the_cbz() {
    let dir = tempfile::tempdir().unwrap();
    let zip = work(dir.path(), "book.zip");
    cbz(
        &zip,
        &[
            ("10.png", &png(10, 5)),
            ("2.jpg", &jpeg(9, 5)),
            ("notes.txt", b"hi"),
        ],
    );
    let seven = work(dir.path(), "book.cb7");
    let options = options_for(OutputFormat::SevenZ);
    iqleb_core::convert(&zip, &work(dir.path(), "book.7z"), &options, |_| {}).unwrap();
    std::fs::rename(work(dir.path(), "book.7z"), &seven).unwrap();
    let output = work(dir.path(), "book.pdf");
    convert(&seven, &output).unwrap();
    assert_eq!(page_sizes(&Parsed::read(&output)), [(9, 5), (10, 5)]);
}
