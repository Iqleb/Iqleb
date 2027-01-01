use iqleb_core::archive::{open_reader, ArchiveFormat, EntryKind, EntryReader, ReadError};

use super::raw::{Member, RawZip};
use super::support::{reseal, Tar};

const MIB: u64 = 1 << 20;
const SCALE: usize = 8;

fn ceiling(input: u64) -> u64 {
    (input * 500).max(64 * MIB)
}

pub fn write(ext: &str, bytes: &[u8]) -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(format!("input.{ext}"));
    std::fs::write(&path, bytes).unwrap();
    (dir, path)
}

fn zip_run(count: usize) -> (u64, u64, Option<ReadError>) {
    let mut members = vec![Member::stored(b"f0", &vec![7; MIB as usize])];
    for index in 1..count {
        members.push(Member {
            body: Vec::new(),
            offset: Some(0),
            name: format!("f{index}").into_bytes(),
            ..members[0].clone()
        });
    }
    let bytes = RawZip::with(members).build();
    let (_dir, path) = write("zip", &bytes);
    let mut reader = open_reader(ArchiveFormat::Zip, &path).unwrap();
    let mut admitted = 0;
    let failure = loop {
        match reader.next_entry() {
            Ok(Some(entry)) => match reader.read_body(&mut [0; 1]) {
                Ok(_) => admitted += entry.compressed_size.unwrap(),
                Err(error) => break Some(error),
            },
            Ok(None) => break None,
            Err(error) => break Some(error),
        }
    };
    (bytes.len() as u64, admitted, failure)
}

#[test]
fn zip_bodies_admitted_stay_within_the_archive_size() {
    let small = 80;
    let (input, admitted, failure) = zip_run(small);
    assert!(failure.is_none(), "{failure:?}");
    assert!(admitted <= ceiling(input), "{admitted}");
    let (input, admitted, failure) = zip_run(small * SCALE);
    assert!(admitted <= ceiling(input), "{admitted}");
    assert!(
        matches!(failure, Some(ReadError::Damaged(_))),
        "{failure:?}"
    );
}

fn tar_run(count: usize) -> (u64, u64, Option<ReadError>) {
    let value = vec![b'a'; MIB as usize - 64];
    let mut tar = Tar::default();
    tar.pax(&[("linkpath", &value)]);
    tar.bytes[156] = b'g';
    reseal(&mut tar.bytes[..512]);
    for index in 0..count {
        tar.entry(&format!("l{index}"), b'2', "t");
    }
    let bytes = tar.finish();
    let (_dir, path) = write("tar", &bytes);
    let mut reader = open_reader(ArchiveFormat::Tar, &path).unwrap();
    let mut copied = 0;
    let failure = loop {
        match reader.next_entry() {
            Ok(Some(entry)) => {
                if let EntryKind::Symlink { target } = entry.kind {
                    copied += target.len() as u64;
                }
            }
            Ok(None) => break None,
            Err(error) => break Some(error),
        }
    };
    (bytes.len() as u64, copied, failure)
}

#[test]
fn tar_global_values_copied_stay_within_the_archive_size() {
    let small = 100;
    let (input, copied, failure) = tar_run(small);
    assert!(failure.is_none(), "{failure:?}");
    assert!(copied <= ceiling(input), "{copied}");
    let (input, copied, failure) = tar_run(small * SCALE);
    assert!(copied <= ceiling(input), "{copied}");
    assert!(
        matches!(failure, Some(ReadError::Damaged(_))),
        "{failure:?}"
    );
}

#[cfg(target_os = "linux")]
mod disc {
    use iqleb_core::archive::{open_reader, ArchiveFormat, ReadError};

    use super::{ceiling, write, MIB, SCALE};
    use crate::iso_archive::support::{dir_record, dot, with_system_use, Image, Node};

    const SECTOR: usize = 2048;
    const ROOT: usize = 18;

    fn thread_bytes_read() -> u64 {
        std::fs::read_to_string("/proc/thread-self/io")
            .unwrap()
            .lines()
            .find_map(|line| line.strip_prefix("rchar: "))
            .unwrap()
            .trim()
            .parse()
            .unwrap()
    }

    fn record(name: &[u8], sector: usize, size: usize, flags: u8, system: &[u8]) -> Vec<u8> {
        let node = Node {
            name: name.to_vec(),
            directory: false,
            lba: sector as u32,
            size: size as u32,
            flags,
            unit: 0,
        };
        with_system_use(dir_record(&node), system)
    }

    fn pack(records: &[Vec<u8>]) -> Vec<u8> {
        let mut out: Vec<u8> = Vec::new();
        for record in records {
            if out.len() % SECTOR + record.len() > SECTOR {
                out.resize(out.len().next_multiple_of(SECTOR), 0);
            }
            out.extend_from_slice(record);
        }
        out.resize(out.len().next_multiple_of(SECTOR), 0);
        out
    }

    fn image(root: &[u8], tail: &[u8]) -> Vec<u8> {
        let mut sectors = Image::new(&[], ROOT as u32).sectors;
        sectors.truncate(ROOT);
        sectors[16][156..190].copy_from_slice(&dot(ROOT as u32, root.len() as u32, 0));
        [&sectors.concat()[..], root, tail].concat()
    }

    fn open(bytes: &[u8]) -> (u64, Option<ReadError>) {
        let (_dir, path) = write("iso", bytes);
        let before = thread_bytes_read();
        let failure = open_reader(ArchiveFormat::Iso, &path).err();
        (thread_bytes_read() - before, failure)
    }

    fn linked(count: usize, bytes: usize) -> Vec<u8> {
        let build = |area: usize| {
            let mut link = b"CE\x1c\x01".to_vec();
            for value in [area as u32, 0, bytes as u32] {
                link.extend_from_slice(&value.to_le_bytes());
                link.extend_from_slice(&value.to_be_bytes());
            }
            let mut records = vec![
                record(&[0], ROOT, 0, 2, b"SP\x07\x01\xbe\xef\0"),
                record(&[1], ROOT, 0, 2, &[]),
            ];
            records.extend(
                (0..count).map(|index| record(format!("F{index:05}").as_bytes(), 0, 0, 0, &link)),
            );
            pack(&records)
        };
        let area = ROOT + build(0).len() / SECTOR;
        image(&build(area), &vec![0; bytes.next_multiple_of(SECTOR)])
    }

    #[test]
    fn iso_record_reads_stay_within_the_image_size() {
        let small = 300;
        let bytes = linked(small, 65_000);
        let (read, failure) = open(&bytes);
        assert!(failure.is_none(), "{failure:?}");
        assert!(read <= ceiling(bytes.len() as u64) + MIB, "{read}");
        let bytes = linked(small * SCALE, 65_000);
        let (read, failure) = open(&bytes);
        assert!(read <= ceiling(bytes.len() as u64) + MIB, "{read}");
        assert!(
            matches!(failure, Some(ReadError::Damaged(_))),
            "{failure:?}"
        );
    }

    #[test]
    fn iso_large_directories_are_read_whole() {
        let (_, failure) = open(&linked(2400, 64));
        assert!(failure.is_none(), "{failure:?}");
    }

    fn nested(count: usize) -> Vec<u8> {
        const SPAN: usize = 512;
        let build = |first: usize, root: usize| {
            let mut records = vec![
                record(&[0], ROOT, root, 2, &[]),
                record(&[1], ROOT, root, 2, &[]),
            ];
            records.extend((0..count).map(|index| {
                record(
                    format!("D{index:05}").as_bytes(),
                    first + index,
                    (count + SPAN - index) * SECTOR,
                    2,
                    &[],
                )
            }));
            pack(&records)
        };
        let root = build(0, 0).len();
        let first = ROOT + root / SECTOR;
        image(&build(first, root), &vec![0; (count + SPAN) * SECTOR])
    }

    #[test]
    fn iso_directory_reads_stay_within_the_image_size() {
        for count in [16, 16 * SCALE] {
            let bytes = nested(count);
            let (read, failure) = open(&bytes);
            assert!(read <= 4 * bytes.len() as u64, "{count}: {read}");
            assert!(
                matches!(failure, Some(ReadError::Damaged(_))),
                "{count}: {failure:?}"
            );
        }
    }
}
