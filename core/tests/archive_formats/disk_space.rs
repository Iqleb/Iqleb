use iqleb_core::archive::{
    open_reader, repack, writer, ArchiveFormat, ArchiveLimits, ArchiveOptions, ArchiveRequest,
    EntryKind, EntryReader,
};
use iqleb_core::ConversionCancellation;

use super::raw::{Member, RawZip};
use super::support::{level, read_all};

const BODY_BYTES: usize = 1 << 20;
const FREE_BYTES: u64 = 64 * 1024;
const NO_TYPE_MODE: u32 = 0o600 << 16;
const UNKNOWN_TYPE_MODE: u32 = 0o150600 << 16;
const FIFO_MODE: u32 = 0o010600 << 16;

fn zeros(external: Option<u32>) -> Member {
    let member = Member::deflated(b"zeros.bin", &vec![0; BODY_BYTES]);
    Member {
        external: external.unwrap_or(member.external),
        ..member
    }
}

fn outcome(member: Member, to: ArchiveFormat, options: &ArchiveOptions) -> (String, usize) {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.zip");
    std::fs::write(&input, RawZip::with(vec![member]).build()).unwrap();
    assert!(input.metadata().unwrap().len() < FREE_BYTES);
    let output = dir.path().join("out.bin");
    let limits = ArchiveLimits::default();
    let cancellation = ConversionCancellation::new();
    let mut request = ArchiveRequest::new(&input, &output, options, &limits, &cancellation);
    request.free_space = |_| Some(FREE_BYTES);
    let mut reader = open_reader(ArchiveFormat::Zip, &input).unwrap();
    let mut target = writer(to).unwrap();
    let mut reports = 0;
    let result = repack(&request, &mut reader, &mut target, |_| reports += 1);
    (
        result.map_or_else(|error| error.kind().to_string(), |_| "converted".into()),
        reports,
    )
}

#[test]
fn an_entry_whose_mode_names_no_known_type_is_planned_at_its_size() {
    for mode in [NO_TYPE_MODE, UNKNOWN_TYPE_MODE] {
        assert_eq!(
            outcome(
                zeros(Some(mode)),
                ArchiveFormat::Tar,
                &ArchiveOptions::default()
            ),
            ("archive-disk-space".to_string(), 0),
            "{mode:o}"
        );
    }
}

#[test]
fn the_declared_total_counts_exactly_the_entries_read_as_files() {
    let typed = |name: &[u8], external| Member {
        external,
        ..Member::stored(name, name)
    };
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.zip");
    let members = vec![
        Member::stored(b"regular", b"regular"),
        typed(b"none", NO_TYPE_MODE),
        typed(b"unknown", UNKNOWN_TYPE_MODE),
        typed(b"zero", 0),
        typed(b"fifo", FIFO_MODE),
        Member {
            external: FIFO_MODE,
            ..Member::stored(b"empty-fifo", b"")
        },
        Member::symlink(b"link", b"regular"),
        Member::stored(b"folder/", b""),
    ];
    std::fs::write(&input, RawZip::with(members).build()).unwrap();

    let declared = open_reader(ArchiveFormat::Zip, &input)
        .unwrap()
        .container()
        .declared_bytes;
    let files: Vec<_> = read_all(&input, ArchiveFormat::Zip)
        .unwrap()
        .into_iter()
        .filter(|item| matches!(item.entry.kind, EntryKind::File))
        .collect();

    assert_eq!(files.len(), 5);
    assert_eq!(
        declared,
        Some(files.iter().map(|item| item.body.len() as u64).sum())
    );
}

#[test]
fn a_target_stored_at_level_0_is_planned_at_the_declared_total() {
    for to in [
        ArchiveFormat::Zip,
        ArchiveFormat::SevenZ,
        ArchiveFormat::Gzip,
        ArchiveFormat::TarGz,
    ] {
        assert_eq!(
            outcome(zeros(None), to, &level(0)),
            ("archive-disk-space".to_string(), 0),
            "{to:?}"
        );
    }
}

#[test]
fn a_target_that_compresses_is_planned_at_the_size_of_the_input() {
    for (to, chosen) in [
        (ArchiveFormat::Zip, 1),
        (ArchiveFormat::SevenZ, 1),
        (ArchiveFormat::Gzip, 1),
        (ArchiveFormat::TarGz, 1),
        (ArchiveFormat::Xz, 0),
        (ArchiveFormat::TarXz, 0),
    ] {
        assert_eq!(
            outcome(zeros(None), to, &level(chosen)).0,
            "converted",
            "{to:?}"
        );
    }
}
