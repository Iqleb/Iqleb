use crate::common::options::options_for;
use crate::orc_support_files::orc_to_csv;
use iqleb_core::{convert, OutputFormat};

#[path = "orc_stripe_scaling/stripes.rs"]
mod stripes;

use stripes::write_stripes;

#[test]
fn many_stripes_keep_their_rows_in_order() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("stripes.orc");
    write_stripes(&path, 600);
    let csv = orc_to_csv(&path);
    let expected: Vec<&str> = std::iter::once("id")
        .chain(std::iter::repeat_n("7", 600))
        .collect();
    assert_eq!(csv.lines().collect::<Vec<_>>(), expected);
}

#[test]
fn a_damaged_stripe_footer_in_the_middle_is_refused_without_short_output() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("stripes.orc");
    let (stripe_len, footer_len) = write_stripes(&path, 5);
    let mut bytes = std::fs::read(&path).unwrap();
    let footer_start = 3 + 3 * stripe_len + stripe_len - footer_len;
    bytes[footer_start..footer_start + footer_len].fill(0xff);
    std::fs::write(&path, bytes).unwrap();
    for to in [OutputFormat::Csv, OutputFormat::Jsonl] {
        let output = dir.path().join("out").with_extension(to.extension());
        let options = options_for(to);
        let error = convert(&path, &output, &options, |_| {}).unwrap_err();
        assert_eq!(error.kind(), "invalid-data", "{error}");
        assert!(!output.exists());
    }
}
