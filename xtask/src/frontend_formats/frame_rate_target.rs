use super::targets_block;

#[test]
fn no_input_of_the_desktop_app_offers_microdvd_which_needs_a_frame_rate() {
    let block = targets_block();
    let offering: Vec<&str> = block
        .lines()
        .filter(|line| line.contains(r#""microdvd""#) && !line.starts_with(r#"  "microdvd": ["#))
        .collect();
    assert_eq!(offering, Vec::<&str>::new());
    assert!(block.contains(r#"  "microdvd": ["plain-text", "srt","#));
}
