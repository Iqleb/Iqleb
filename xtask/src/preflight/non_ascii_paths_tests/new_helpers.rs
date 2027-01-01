use super::*;

#[test]
fn nul_separated_keeps_every_name_exactly_and_drops_the_trailing_terminator() {
    let listing = "a b.md\0é.md\0q\"uote\0back\\slash\0tab\tname\0new\nline\0😀.md\0";
    assert_eq!(
        nul_separated(listing.as_bytes()),
        [
            "a b.md",
            "é.md",
            "q\"uote",
            "back\\slash",
            "tab\tname",
            "new\nline",
            "😀.md"
        ]
    );
    assert!(nul_separated(b"").is_empty());
    assert!(nul_separated(b"\0").is_empty());
}

#[test]
fn staged_present_files_leave_out_deletions() {
    let repo = base_repo();
    write_file(repo.path(), "docs/é.md", "x\n");
    git_in(repo.path(), &["rm", "--quiet", "tracked.txt"]);
    git_in(repo.path(), &["add", "."]);
    assert_eq!(staged_present_files(repo.path()), ["docs/é.md"]);
    let mut every = staged_files_in(repo.path(), None);
    every.sort();
    assert_eq!(every, ["docs/é.md", "tracked.txt"]);
}
