use crate::*;

#[test]
fn an_unregistered_pair_has_no_maturity() {
    assert_eq!(
        route_maturity(InputFormat::Pdf, OutputFormat::Msgpack),
        None
    );
    assert_eq!(route_maturity(InputFormat::Csv, OutputFormat::Csv), None);
}

#[test]
fn maturity_tokens_are_stable_and_distinct() {
    assert_eq!(Maturity::Stable.token(), "stable");
    assert_eq!(Maturity::Beta.token(), "beta");
    assert!(Maturity::Beta.is_beta());
    assert!(!Maturity::Stable.is_beta());
}

#[test]
fn a_stable_selection_keeps_the_plain_menu_label() {
    for output in allowed_outputs(InputFormat::Csv) {
        let expected = match output {
            OutputFormat::Markdown => "to Markdown (beta)",
            OutputFormat::Pdf => "to PDF (beta)",
            _ => output.menu_label(),
        };
        assert_eq!(menu_label_for(&[InputFormat::Csv], *output), expected);
    }
    assert_eq!(
        selection_maturity(&[InputFormat::Csv, InputFormat::Tsv], OutputFormat::Parquet),
        Maturity::Stable
    );
    assert_eq!(
        selection_maturity(&[], OutputFormat::Parquet),
        Maturity::Stable
    );
}
