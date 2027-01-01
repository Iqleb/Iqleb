use std::io::Cursor;
use std::path::Path;
use std::process::Command;

use iqleb_core::archive::{
    open_reader, repack, writer, ArchiveFormat, ArchiveLimits, ArchiveRequest, Entry, EntryKind,
    EntryWriter, ZipWriter,
};
use iqleb_core::ConversionCancellation;

use super::sevenz_blocks::mixed;
use super::support::{level, read_all, Tar};

const KIB: usize = 1024;
const PIECE: usize = 256 * KIB;
const AMPLE: usize = usize::MAX;
const STRIPE: usize = 90 * KIB;

fn words(bytes: usize) -> Vec<u8> {
    let mut state = 1337_u64;
    let mut out = Vec::with_capacity(bytes + 16);
    while out.len() < bytes {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        let word = (state >> 40) % 4000;
        let word = word * word / 4000;
        for at in 0..2 + word % 8 {
            out.push(b'a' + ((word * (7 + at * 13) + at * word / 3) % 26) as u8);
        }
        out.extend_from_slice(if (state >> 33).is_multiple_of(12) {
            b".\n"
        } else {
            b" "
        });
    }
    out.truncate(bytes);
    out
}

fn tree() -> Vec<(Entry, Vec<u8>)> {
    let body = mixed(3 * PIECE + 777, STRIPE);
    let mut tree = vec![(Entry::new("folder", EntryKind::Directory, 0), Vec::new())];
    let mut file = |body: &[u8]| {
        let name = format!("folder/{}", tree.len());
        let entry = Entry::new(name, EntryKind::File, body.len() as u64);
        tree.push((entry, body.to_vec()));
    };
    for size in [
        0,
        1,
        32 * KIB - 1,
        32 * KIB,
        32 * KIB + 1,
        PIECE - 1,
        PIECE,
        PIECE + 1,
        2 * PIECE,
        body.len(),
    ] {
        file(&body[..size]);
    }
    for at in 0..3000 {
        file(&body[at..at + at % 40]);
    }
    file(&body);
    let target = b"folder/1".to_vec();
    tree.push((
        Entry::new("link", EntryKind::Symlink { target }, 0),
        Vec::new(),
    ));
    tree.push((Entry::new("last", EntryKind::Directory, 0), Vec::new()));
    tree
}

fn pack(
    tree: &[(Entry, Vec<u8>)],
    level: u32,
    feed: usize,
    mut plan: impl FnMut(usize) -> (usize, usize),
) -> Vec<u8> {
    let cancellation = ConversionCancellation::new();
    let mut target = ZipWriter::new();
    let mut sink = Cursor::new(Vec::new());
    target.begin(&mut sink, Some(level)).unwrap();
    for (at, (entry, body)) in tree.iter().enumerate() {
        let (room, jobs) = plan(at);
        target.allot(room, jobs, &cancellation);
        target.start_entry(&mut sink, entry).unwrap();
        for part in body.chunks(feed) {
            target.write_body(&mut sink, part).unwrap();
        }
        target.finish_entry(&mut sink).unwrap();
    }
    target.finish(&mut sink).unwrap();
    sink.into_inner()
}

fn tests_clean(path: &Path) {
    for (program, argument) in [("7z", "t"), ("unzip", "-tq")] {
        if let Ok(output) = Command::new(program).arg(argument).arg(path).output() {
            assert!(
                output.status.success(),
                "{program}: {}",
                String::from_utf8_lossy(&output.stdout)
            );
        }
    }
}

#[test]
fn the_bytes_do_not_depend_on_workers_memory_or_feed_size() {
    let tree = tree();
    for level in [1, 3, 6, 9] {
        let one = pack(&tree, level, 64 * KIB, |_| (AMPLE, 1));
        for (room, jobs) in [(AMPLE, 2), (AMPLE, 5), (AMPLE, 16), (0, 16)] {
            assert!(
                one == pack(&tree, level, 64 * KIB, |_| (room, jobs)),
                "level {level}, {jobs} workers"
            );
        }
        for feed in [777, PIECE * 2 + 5] {
            for jobs in [1, 3] {
                assert!(
                    one == pack(&tree, level, feed, |_| (AMPLE, jobs)),
                    "level {level}, {feed} bytes at a time, {jobs} workers"
                );
            }
        }
    }
}

#[test]
fn a_piece_does_not_depend_on_the_piece_packed_before_it() {
    let body = words(8 * PIECE);
    let entry = Entry::new("words", EntryKind::File, body.len() as u64);
    let tree = [(entry, body)];
    for level in [1, 3, 6, 9] {
        let one = pack(&tree, level, 64 * KIB, |_| (AMPLE, 1));
        assert!(
            one == pack(&tree, level, 64 * KIB, |_| (AMPLE, 4)),
            "level {level}"
        );
    }
}

#[test]
fn workers_are_charged_when_they_fit_and_only_then() {
    let cancellation = ConversionCancellation::new();
    let charge = |level, room, jobs| {
        let mut target = writer(ArchiveFormat::Zip).unwrap();
        target.prepare(Some(level));
        target.allot(room, jobs, &cancellation);
        target.working_set_bytes() / KIB
    };
    assert_eq!(charge(6, AMPLE, 4), 320 + 960 + 4 * 2560);
    assert_eq!(charge(6, 320 * KIB + 960 * KIB + 2 * 2560 * KIB, 4), 6400);
    for (level, room, jobs) in [(6, 0, 16), (6, AMPLE, 1), (0, AMPLE, 4)] {
        assert_eq!(charge(level, room, jobs), 320, "level {level}, {jobs}");
    }
}

#[test]
fn losing_and_regaining_workers_keeps_the_bytes() {
    let tree = tree();
    let one = pack(&tree, 6, 64 * KIB, |_| (AMPLE, 1));
    for modulus in [2, 7, 500] {
        let changed = pack(&tree, 6, 64 * KIB, |at| {
            (AMPLE, if at / modulus % 2 == 0 { 4 } else { 1 })
        });
        assert!(one == changed, "a change every {modulus} entries");
    }
}

#[test]
fn losing_some_workers_releases_the_pieces_they_packed() {
    let cancellation = ConversionCancellation::new();
    let body = words(17 * PIECE);
    let mut target = ZipWriter::new();
    let mut sink = Cursor::new(Vec::new());
    target.begin(&mut sink, Some(9)).unwrap();
    target.allot(AMPLE, 16, &cancellation);
    let file = Entry::new("a", EntryKind::File, body.len() as u64);
    target.start_entry(&mut sink, &file).unwrap();
    target.write_body(&mut sink, &body).unwrap();
    target.finish_entry(&mut sink).unwrap();
    target.allot(AMPLE, 2, &cancellation);
    let folder = Entry::new("b", EntryKind::Directory, 0);
    target.start_entry(&mut sink, &folder).unwrap();
    let released = sink.get_ref().len();
    target.finish_entry(&mut sink).unwrap();
    target.finish(&mut sink).unwrap();
    let total = sink.get_ref().len();
    assert!(released > total / 2, "{released} of {total} bytes");
}

#[test]
fn every_kind_and_size_of_entry_unpacks_identically() {
    let tree = tree();
    let dir = tempfile::tempdir().unwrap();
    for level in [0, 1, 6, 9] {
        let path = dir.path().join(format!("{level}.zip"));
        std::fs::write(&path, pack(&tree, level, 64 * KIB, |_| (AMPLE, 4))).unwrap();
        let listed = read_all(&path, ArchiveFormat::Zip).unwrap();
        assert_eq!(listed.len(), tree.len());
        for (found, (entry, body)) in listed.iter().zip(&tree) {
            assert_eq!(found.entry.kind, entry.kind, "level {level}");
            assert!(found.body == *body, "level {level}: {:?}", found.entry.name);
        }
        tests_clean(&path);
    }
}

#[test]
fn a_low_memory_run_writes_the_same_archive_inside_its_budget() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.tar");
    let mut tar = Tar::default();
    tar.file("body.bin", &mixed(5 * PIECE, STRIPE));
    std::fs::write(&input, tar.finish()).unwrap();
    let mut archives = Vec::new();
    for memory in [KIB * KIB, 64 * KIB * KIB] {
        let output = dir.path().join(format!("{memory}.zip"));
        let limits = ArchiveLimits {
            memory_bytes: Some(memory),
            ..ArchiveLimits::default()
        };
        let cancellation = ConversionCancellation::new();
        let options = level(6);
        let report = repack(
            &ArchiveRequest::new(&input, &output, &options, &limits, &cancellation),
            &mut open_reader(ArchiveFormat::Tar, &input).unwrap(),
            &mut writer(ArchiveFormat::Zip).unwrap(),
            |_| {},
        )
        .unwrap();
        assert!(report.peak_memory_bytes <= memory, "{memory}");
        archives.push(std::fs::read(output).unwrap());
    }
    assert!(archives[0] == archives[1]);
}
