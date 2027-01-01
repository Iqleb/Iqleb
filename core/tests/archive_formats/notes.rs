use iqleb_core::archive::ArchiveNote;

#[test]
fn entry_counts_use_the_plural_entries() {
    let note = ArchiveNote::OwnersDropped {
        count: 2,
        format: "ZIP",
    };
    assert_eq!(
        note.text(),
        "Left out the owner and group of 2 entries: ZIP does not hold them."
    );
}
