use std::io::Cursor;
use std::path::Path;
use std::process::Command;

use iqleb_core::archive::{
    open_reader, repack, writer, ArchiveFormat, ArchiveLimits, ArchiveOptions, ArchiveRequest,
    Entry, EntryKind, EntryWriter, SevenZWriter,
};
use iqleb_core::ConversionCancellation;

use super::raw::crc32;
use super::support::{level, list, Tar};

const MIB: usize = 1 << 20;
const BLOCK: usize = 4 * MIB;
const AMPLE: usize = usize::MAX;
const STRIPE: usize = 300 * 1024;

pub fn mixed(bytes: usize, stripe: usize) -> Vec<u8> {
    let mut state = 1337_u64;
    let mut out = Vec::with_capacity(bytes + 64);
    while out.len() < bytes {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        if (out.len() / stripe).is_multiple_of(3) {
            out.extend_from_slice(&(state ^ (state >> 29)).to_le_bytes());
        } else {
            out.extend_from_slice(format!("row {} of {}\n", state >> 50, out.len()).as_bytes());
        }
    }
    out.truncate(bytes);
    out
}

fn pack(
    bodies: &[&[u8]],
    level: u32,
    feed: usize,
    mut plan: impl FnMut(usize) -> (usize, usize),
) -> Vec<u8> {
    let cancellation = ConversionCancellation::new();
    let mut target = SevenZWriter::new();
    let mut sink = Cursor::new(Vec::new());
    target.prepare(Some(level));
    target.begin(&mut sink, Some(level)).unwrap();
    let mut step = 0;
    for (at, body) in bodies.iter().enumerate() {
        let entry = Entry::new(format!("{at}"), EntryKind::File, body.len() as u64);
        target.start_entry(&mut sink, &entry).unwrap();
        for part in body.chunks(feed) {
            let (room, jobs) = plan(step);
            target.allot(room, jobs, &cancellation);
            target.write_body(&mut sink, part).unwrap();
            step += 1;
        }
        target.finish_entry(&mut sink).unwrap();
    }
    target.finish(&mut sink).unwrap();
    sink.into_inner()
}

fn seven_zip_unpacks(path: &Path, want: &[u8]) {
    for program in ["7z", "7zz", "7za", "7zr"] {
        let Ok(output) = Command::new(program).args(["x", "-so"]).arg(path).output() else {
            continue;
        };
        assert!(output.status.success(), "{program} {}", path.display());
        assert!(output.stdout == want, "{program} {}", path.display());
        return;
    }
}

#[test]
fn the_bytes_do_not_depend_on_workers_memory_or_feed_size() {
    let body = mixed(3 * BLOCK + 12_345, STRIPE);
    let bodies = [&body[..5 * MIB], &body[5 * MIB..], &body[..10]];
    let one = pack(&bodies, 1, 64 * 1024, |_| (AMPLE, 1));
    for jobs in [2, 3, 12] {
        assert!(
            one == pack(&bodies, 1, 64 * 1024, |_| (AMPLE, jobs)),
            "{jobs} workers"
        );
    }
    assert!(one == pack(&bodies, 1, 64 * 1024, |_| (0, 12)), "no room");
    assert!(one == pack(&bodies, 1, 777, |_| (AMPLE, 4)), "small feeds");
}

#[test]
fn losing_and_regaining_workers_inside_a_block_keeps_the_bytes() {
    let body = mixed(4 * BLOCK, STRIPE);
    let one = pack(&[&body], 1, 64 * 1024, |_| (AMPLE, 1));
    for (from, to) in [(10, 200), (70, 90), (100, usize::MAX)] {
        let changed = pack(&[&body], 1, 64 * 1024, |step| {
            (AMPLE, if (from..to).contains(&step) { 1 } else { 3 })
        });
        assert!(one == changed, "one worker from step {from} to {to}");
    }
}

#[test]
fn an_entry_without_a_body_releases_the_blocks_of_lost_workers() {
    let cancellation = ConversionCancellation::new();
    let body = mixed(3 * BLOCK, STRIPE);
    let mut target = SevenZWriter::new();
    let mut sink = Cursor::new(Vec::new());
    target.begin(&mut sink, Some(1)).unwrap();
    target.allot(AMPLE, 4, &cancellation);
    let file = Entry::new("a", EntryKind::File, body.len() as u64);
    target.start_entry(&mut sink, &file).unwrap();
    target.write_body(&mut sink, &body).unwrap();
    target.finish_entry(&mut sink).unwrap();
    target.allot(0, 4, &cancellation);
    let folder = Entry::new("b", EntryKind::Directory, 0);
    target.start_entry(&mut sink, &folder).unwrap();
    let released = sink.get_ref().len();
    target.finish_entry(&mut sink).unwrap();
    target.finish(&mut sink).unwrap();
    let left = sink.get_ref().len() - released;
    assert!(left < 1024, "{left} bytes were still held");
}

#[test]
fn bodies_around_a_block_boundary_unpack_identically() {
    let body = mixed(2 * BLOCK + 1, STRIPE);
    let dir = tempfile::tempdir().unwrap();
    for size in [1, BLOCK - 1, BLOCK, BLOCK + 1, 2 * BLOCK, 2 * BLOCK + 1] {
        for jobs in [1, 3] {
            let path = dir.path().join("out.7z");
            std::fs::write(
                &path,
                pack(&[&body[..size]], 1, 64 * 1024, |_| (AMPLE, jobs)),
            )
            .unwrap();
            let listed = list(&path);
            assert_eq!(listed.len(), 1);
            assert!(listed[0].body == body[..size], "{size} bytes, {jobs} jobs");
            seven_zip_unpacks(&path, &body[..size]);
        }
    }
}

#[test]
fn every_level_unpacks_after_a_reset_at_its_block_size() {
    let body = mixed(9 * MIB, STRIPE);
    let dir = tempfile::tempdir().unwrap();
    for level in 2..=9 {
        let path = dir.path().join(format!("{level}.7z"));
        std::fs::write(&path, pack(&[&body], level, MIB, |_| (AMPLE, 2))).unwrap();
        assert_eq!(crc32(&list(&path)[0].body), crc32(&body), "level {level}");
        seven_zip_unpacks(&path, &body);
    }
}

#[test]
fn four_workers_at_the_default_level_are_charged_the_documented_memory() {
    let mut target = writer(ArchiveFormat::SevenZ).unwrap();
    target.prepare(None);
    target.allot(AMPLE, 4, &ConversionCancellation::new());
    assert_eq!(target.working_set_bytes() / MIB, 244);
}

#[test]
fn the_working_set_stays_inside_the_room_once_one_encoder_fits() {
    let cancellation = ConversionCancellation::new();
    for (level, encoder) in (1..=9).zip([9, 17, 32, 48, 48, 94, 186, 370, 674]) {
        let mut target = SevenZWriter::new();
        target.prepare(Some(level));
        target.allot(0, 16, &cancellation);
        let least = target.working_set_bytes();
        assert_eq!(least / MIB, encoder, "level {level}");
        for room in (least..least * 24).step_by(least / 3) {
            target.allot(room, 16, &cancellation);
            assert!(target.working_set_bytes() <= room, "level {level}: {room}");
        }
        assert!(target.working_set_bytes() > 8 * least, "level {level}");
    }
}

fn tar_of(dir: &Path, body: &[u8]) -> std::path::PathBuf {
    let path = dir.join("in.tar");
    let mut tar = Tar::default();
    tar.file("body.bin", body);
    std::fs::write(&path, tar.finish()).unwrap();
    path
}

#[test]
fn a_run_with_memory_for_one_encoder_writes_the_same_archive() {
    let dir = tempfile::tempdir().unwrap();
    let input = tar_of(dir.path(), &mixed(9 * MIB, STRIPE));
    let mut archives = Vec::new();
    for memory in [50 * MIB, 95 * MIB, 180 * MIB, 250 * MIB] {
        let output = dir.path().join(format!("{memory}.7z"));
        let limits = ArchiveLimits {
            memory_bytes: Some(memory),
            ..ArchiveLimits::default()
        };
        let cancellation = ConversionCancellation::new();
        let options = level(5);
        let report = repack(
            &ArchiveRequest::new(&input, &output, &options, &limits, &cancellation),
            &mut open_reader(ArchiveFormat::Tar, &input).unwrap(),
            &mut writer(ArchiveFormat::SevenZ).unwrap(),
            |_| {},
        )
        .unwrap();
        assert!(report.peak_memory_bytes <= memory, "{memory}");
        archives.push(std::fs::read(output).unwrap());
    }
    assert!(archives.windows(2).all(|pair| pair[0] == pair[1]));
}

#[test]
fn cancelling_while_blocks_are_packed_reports_a_cancelled_run() {
    let dir = tempfile::tempdir().unwrap();
    let body = mixed(3 * BLOCK, STRIPE);
    let input = tar_of(dir.path(), &body);
    let output = dir.path().join("out.7z");
    for at in [BLOCK + MIB, body.len()] {
        let cancellation = ConversionCancellation::new();
        let canceller = cancellation.clone();
        let error = repack(
            &ArchiveRequest::new(
                &input,
                &output,
                &ArchiveOptions::default(),
                &ArchiveLimits::default(),
                &cancellation,
            ),
            &mut open_reader(ArchiveFormat::Tar, &input).unwrap(),
            &mut writer(ArchiveFormat::SevenZ).unwrap(),
            |progress| {
                if progress.bytes_done >= at as u64 {
                    canceller.cancel();
                }
            },
        )
        .unwrap_err();
        assert_eq!(error.kind(), "cancelled", "at {at}");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }
}
