use iqleb_core::archive::{
    inspect_archive, open_reader, ArchiveError, ArchiveFormat, ArchiveLimits, EntryReader, Refusal,
};
use iqleb_core::ConversionCancellation;

use super::raw::{Member, RawZip};
use super::reading_bounds::write;
use super::support::{find_all, EOCD};

fn members(count: usize) -> Vec<Member> {
    (0..count)
        .map(|index| Member::stored(format!("f{index}").as_bytes(), b""))
        .collect()
}

fn counts(bytes: &[u8]) -> (u64, u64) {
    let (_dir, path) = write("zip", bytes);
    let mut reader = open_reader(ArchiveFormat::Zip, &path).unwrap();
    let declared = reader.container().declared_entries.unwrap();
    let mut read = 0;
    while reader.next_entry().unwrap().is_some() {
        read += 1;
    }
    (declared, read)
}

#[test]
fn entries_beyond_the_16_bit_count_are_read() {
    for count in [65_535, 65_536, 66_000] {
        let bytes = RawZip::with(members(count)).build();
        assert_eq!(counts(&bytes), (count as u64, count as u64));
    }
}

#[test]
fn the_declared_total_covers_every_entry() {
    let mut all = members(65_536);
    all.push(Member::stored(b"last", b"12345"));
    let (_dir, path) = write("zip", &RawZip::with(all).build());
    let reader = open_reader(ArchiveFormat::Zip, &path).unwrap();
    assert_eq!(reader.container().declared_bytes, Some(5));
}

#[test]
fn a_record_after_the_last_entry_is_not_counted() {
    let mut bytes = RawZip::with(members(65_537)).build();
    let end = *find_all(&bytes, EOCD).last().unwrap();
    let size = u32::from_le_bytes(bytes[end + 12..end + 16].try_into().unwrap());
    let signature = b"PK\x05\x05\x32\x00".iter().copied().chain([7; 50]);
    bytes[end + 12..end + 16].copy_from_slice(&(size + 56).to_le_bytes());
    bytes.splice(end..end, signature);
    assert_eq!(counts(&bytes), (65_537, 65_537));
}

#[test]
fn any_other_count_is_read_as_declared() {
    let mut archive = RawZip::with(members(65_600));
    archive.declared_entries = Some(63);
    assert_eq!(counts(&archive.build()), (63, 63));
}

#[test]
fn a_wrapped_count_beyond_the_entry_limit_refuses() {
    let limits = ArchiveLimits::default();
    let mut bytes = Vec::new();
    for _ in 0..=limits.max_entries {
        bytes.extend(b"PK\x01\x02");
        bytes.extend([0; 42]);
    }
    let size = bytes.len() as u32;
    bytes.extend(EOCD);
    bytes.extend([0; 8]);
    bytes.extend(size.to_le_bytes());
    bytes.extend([0; 6]);
    let (_dir, path) = write("zip", &bytes);
    let mut reader = open_reader(ArchiveFormat::Zip, &path).unwrap();
    let outcome = inspect_archive(&path, &mut reader, &limits, &ConversionCancellation::new());
    match outcome {
        Err(ArchiveError::Refused(Refusal::EntryCount { limit, .. })) => {
            assert_eq!(limit, limits.max_entries);
        }
        other => panic!("{other:?}"),
    }
}
