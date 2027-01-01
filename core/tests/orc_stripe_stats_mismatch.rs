use crate::orc_footer_codecs::{assert_refused, plain_orc, UNDECODABLE};
use crate::orc_support_files::{split_tail, with_tail};
use orc_rust::proto::Metadata;
use prost::Message;

#[test]
fn stripe_statistics_that_disagree_with_the_stripe_count_are_refused_as_damaged() {
    let dir = tempfile::tempdir().unwrap();
    let plain = plain_orc();
    let (footer_start, postscript, footer) = split_tail(&plain);
    let metadata_start = footer_start - postscript.metadata_length() as usize;
    let metadata = Metadata {
        stripe_stats: vec![Default::default(); 2],
    };
    let bytes = with_tail(
        plain[..metadata_start].to_vec(),
        &metadata.encode_to_vec(),
        &footer.encode_to_vec(),
        postscript,
    );
    assert_refused(
        dir.path(),
        "stats_mismatch.orc",
        &bytes,
        "invalid-data",
        UNDECODABLE,
    );
}
