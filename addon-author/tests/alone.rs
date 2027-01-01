#[test]
fn no_other_crate_of_iqleb_needs_the_author_crate() {
    let lock = include_str!("../../Cargo.lock");
    assert_eq!(lock.matches("name = \"iqleb-addon-author\"").count(), 1);
    assert!(!lock.contains("\n \"iqleb-addon-author\""));
}
