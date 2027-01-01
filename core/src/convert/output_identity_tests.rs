use std::path::Path;

use super::output_identity::{decomposed, output_identity};

const COMPOSED: &str = "caf\u{e9}/\u{ac00}\u{1e69}.parquet";
const DECOMPOSED: &str = "cafe\u{301}/\u{1100}\u{1161}s\u{323}\u{307}.parquet";

#[test]
fn composed_and_decomposed_names_share_one_decomposed_spelling() {
    assert_eq!(decomposed(Path::new(COMPOSED)), Path::new(DECOMPOSED));
    assert_eq!(decomposed(Path::new(DECOMPOSED)), Path::new(DECOMPOSED));
}

#[test]
fn compatibility_and_case_variants_keep_their_own_spelling() {
    assert_ne!(
        decomposed(Path::new("\u{fb01}.parquet")),
        decomposed(Path::new("fi.parquet"))
    );
    assert_ne!(
        decomposed(Path::new("\u{c4}.parquet")),
        decomposed(Path::new("\u{e4}.parquet"))
    );
}

#[test]
fn only_macos_gives_both_spellings_one_identity() {
    assert_eq!(
        output_identity(Path::new(COMPOSED)) == output_identity(Path::new(DECOMPOSED)),
        cfg!(target_os = "macos")
    );
}
