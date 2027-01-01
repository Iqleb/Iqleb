use iqleb_core::archive::{NameProblem, Refusal};

fn path() -> String {
    "in.zip".to_string()
}

fn output() -> String {
    "out.tar".to_string()
}

fn entry() -> String {
    "a.txt".to_string()
}

type Case = (Refusal, &'static [&'static str], &'static str, &'static str);

pub fn cases() -> [Case; 25] {
    let name = |problem| Refusal::Name {
        path: path(),
        entry: entry(),
        problem,
    };
    [
        (name(NameProblem::Empty), &["path", "entry"], "archive-name-empty", "'in.zip' has an entry with an empty name ('a.txt'), so Iqleb refuses the whole archive."),
        (name(NameProblem::TooLong { bytes: 5000, limit: 4096 }), &["path", "entry", "bytes", "limit"], "archive-name-length", "'in.zip' has an entry name of 5,000 bytes, above the 4,096 Iqleb accepts ('a.txt'), so Iqleb refuses the whole archive."),
        (name(NameProblem::Nul), &["path", "entry"], "archive-name-nul", "'in.zip' has an entry name that contains a NUL byte ('a.txt'), so Iqleb refuses the whole archive."),
        (name(NameProblem::Absolute), &["path", "entry"], "archive-name-absolute", "'in.zip' has an entry with an absolute path ('a.txt'), so Iqleb refuses the whole archive."),
        (name(NameProblem::DriveLetter), &["path", "entry"], "archive-name-drive", "'in.zip' has an entry name that starts with a drive letter ('a.txt'), so Iqleb refuses the whole archive."),
        (name(NameProblem::ParentComponent), &["path", "entry"], "archive-name-parent", "'in.zip' has an entry name with a '..' component ('a.txt'), so Iqleb refuses the whole archive."),
        (name(NameProblem::Duplicate), &["path", "entry"], "archive-name-duplicate", "'in.zip' holds two entries with the same name ('a.txt'), so Iqleb refuses the whole archive."),
        (Refusal::EncryptedEntry { path: path(), entry: entry() }, &["path", "entry"], "archive-encrypted", "'in.zip' has an encrypted entry ('a.txt'). Iqleb does not handle passwords; decrypt the archive with the tool that made it, then convert it."),
        (Refusal::EncryptedHeaders { path: path() }, &["path"], "archive-encrypted-headers", "'in.zip' encrypts its list of entries. Iqleb does not handle passwords; decrypt the archive with the tool that made it, then convert it."),
        (Refusal::MultiVolume { path: path() }, &["path"], "archive-multi-volume", "'in.zip' is one part of a split or multi-volume archive. Join the parts into one archive with the tool that made them, then convert it."),
        (Refusal::SelfExtracting { path: path() }, &["path"], "archive-self-extracting", "'in.zip' is a self-extracting program, not a plain archive. Iqleb does not convert executables."),
        (Refusal::EntryCount { path: path(), limit: 1_000_000 }, &["path", "limit"], "archive-entry-limit", "'in.zip' holds more than 1,000,000 entries, the most Iqleb converts in one archive."),
        (Refusal::TotalBytes { path: path(), bytes: 70 << 30, limit: 64 << 30 }, &["path", "size", "limit"], "archive-total-limit", "'in.zip' unpacks to at least 70.0 GiB, above the 64.0 GiB Iqleb converts in one archive."),
        (Refusal::EntryBytes { path: path(), entry: entry(), bytes: 100 << 20, ceiling: 64 << 20 }, &["path", "entry", "size", "ceiling"], "archive-entry-ratio", "'in.zip' has an entry ('a.txt') that unpacks to 100.0 MiB, above the 64.0 MiB its compressed size allows."),
        (Refusal::SizeMismatch { path: path(), entry: entry(), declared: 10, actual: 3 }, &["path", "entry", "declared", "actual"], "archive-size-mismatch", "'in.zip' is damaged: the entry 'a.txt' declares 10 bytes but holds 3."),
        (Refusal::SizeMismatch { path: path(), entry: entry(), declared: 3, actual: 4 }, &["path", "entry", "declared", "actual"], "archive-size-mismatch", "'in.zip' is damaged: the entry 'a.txt' declares 3 bytes but holds more than 3."),
        (Refusal::HardlinkBytes { path: path(), entry: entry(), bytes: 300 << 20, limit: 256 << 20 }, &["path", "entry", "size", "limit"], "archive-hardlink-limit", "'in.zip' has a hard link ('a.txt') to 300.0 MiB, above the 256.0 MiB Iqleb copies for one link."),
        (Refusal::HardlinkTarget { path: path(), entry: entry() }, &["path", "entry"], "archive-hardlink-target", "'in.zip' has a hard link ('a.txt') that does not point to an earlier file in the archive."),
        (Refusal::SymlinkUnsupported { output: output(), format: "zip", entry: entry() }, &["output", "format", "entry"], "archive-symlink-unsupported", "Cannot write 'out.tar': zip cannot hold the symbolic link 'a.txt', and Iqleb never follows links. Choose a format that holds links."),
        (Refusal::Memory { path: path(), bytes: 2 << 30, budget: 1 << 30 }, &["path", "size", "limit"], "archive-needs-memory", "Converting 'in.zip' needs about 2.0 GiB of working memory, above the 1.0 GiB this run may use. Free memory or raise IQLEB_MEMORY_BUDGET_MB, then try again."),
        (Refusal::DiskSpace { output: output(), bytes: 2 << 30, available: 1 << 30 }, &["output", "size", "available"], "archive-disk-space", "Cannot write 'out.tar': it needs about 2.0 GiB and its drive has 1.0 GiB free. Free some space or choose another folder."),
        (Refusal::SameFormat { output: output(), format: "tar" }, &["output", "format"], "archive-same-format", "Cannot write 'out.tar': it would be the same tar archive again. Set a compression level to repack it."),
        (Refusal::LevelUnsupported { output: output(), format: "tar" }, &["output", "format"], "archive-level-unsupported", "Cannot write 'out.tar': tar has no compression level. Remove the level, or choose a format that has one."),
        (Refusal::LevelRange { output: output(), level: 23, min: 0, max: 9 }, &["output", "level", "min", "max"], "archive-level-range", "Cannot write 'out.tar': compression level 23 is outside the 0 to 9 its format accepts."),
        (Refusal::FidelityLoss { output: output(), kinds: "archive-special-dropped".to_string() }, &[], "archive-fidelity-loss", "Refusing to write 'out.tar': the conversion would lose fidelity (archive-special-dropped). Nothing was written to that path."),
    ]
}

#[test]
fn every_refusal_has_a_stable_kind_and_wording() {
    for (refusal, _, kind, text) in cases() {
        assert_eq!((refusal.kind(), refusal.to_string().as_str()), (kind, text));
    }
}
