use super::say;

#[test]
fn a_sentence_without_a_window_or_with_a_nul_byte_does_no_harm() {
    say("Converted orders.csv to Parquet.");
    say("orders\0.csv");
}
