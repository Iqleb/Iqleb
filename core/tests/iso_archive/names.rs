use super::support::note_text;

#[test]
fn the_chosen_name_set_is_reported() {
    assert!(note_text("rock-ridge-joliet.iso").contains("Rock Ridge"));
    assert!(note_text("rock-ridge.iso").contains("Rock Ridge"));
    assert!(note_text("joliet.iso").contains("Joliet"));
    assert!(note_text("plain.iso").contains("ISO 9660"));
}
