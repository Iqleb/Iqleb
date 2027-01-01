use super::book_tests::xls_book::{container, record};
use super::check;

fn xls_reader_seeded(records: usize) -> Vec<u8> {
    let mut stream = record(0x0809, &[0, 6, 5, 0]);
    for _ in 0..records {
        stream.extend(record(0x0085, &[0, 0, 0, 0, 0, 0, 1, 0, b's']));
    }
    stream.extend(record(0x000A, &[]));
    container(&stream)
}

fn xls_reader_seeded_older(versions: &[u8], records: usize) -> Vec<u8> {
    let mut stream = Vec::new();
    for version in versions {
        stream.extend(record(0x0809, &[0, *version, 5, 0]));
    }
    for _ in 0..records {
        stream.extend(record(0x0085, &[0; 7]));
    }
    stream.extend(record(0x000A, &[]));
    container(&stream)
}

fn xls_reader_seeded_continued(records: usize) -> Vec<u8> {
    let mut stream = record(0x0809, &[0, 6, 5, 0]);
    let listed = record(0x0085, &[0, 0, 0, 0, 0, 0, 1, 0, b's']).len();
    let end = record(0x000A, &[]);
    let start = u32::try_from(stream.len() + records * listed + end.len()).unwrap();
    for _ in 0..records {
        let mut body = start.to_le_bytes().to_vec();
        body.extend([0, 0, 1, 0, b's']);
        stream.extend(record(0x0085, &body));
    }
    stream.extend(&end);
    stream.extend(&end);
    for _ in 0..records {
        stream.extend(record(0x003C, &[]));
    }
    container(&stream)
}

fn assert_refused_at_both_sizes(family: impl Fn(usize) -> Vec<u8>) {
    let dir = tempfile::tempdir().unwrap();
    for records in [1_000, 8_000] {
        let path = dir.path().join("book.xls");
        std::fs::write(&path, family(records)).unwrap();
        let error = check(&path, u64::MAX).unwrap_err();
        assert!(error.to_string().contains("overlap"), "{error}");
    }
}

#[test]
fn a_seeded_xls_reader_family_is_refused_at_both_sizes() {
    assert_refused_at_both_sizes(xls_reader_seeded);
}

#[test]
fn a_second_seeded_xls_reader_family_is_refused_at_both_sizes() {
    assert_refused_at_both_sizes(|records| xls_reader_seeded_older(&[5], records));
}

#[test]
fn a_third_seeded_xls_reader_family_is_refused_at_both_sizes() {
    assert_refused_at_both_sizes(|records| xls_reader_seeded_older(&[6, 5], records));
}

#[test]
fn a_fourth_seeded_xls_reader_family_is_refused_at_both_sizes() {
    assert_refused_at_both_sizes(xls_reader_seeded_continued);
}

#[test]
fn a_fifth_seeded_xls_reader_family_is_refused_at_both_sizes() {
    assert_refused_at_both_sizes(|records| {
        let mut stream = record(0x0809, &[0, 6, 5, 0]);
        for _ in 0..records {
            stream.extend(record(0x0085, &[0; 6]));
        }
        stream.extend(record(0x000A, &[]));
        container(&stream)
    });
}

#[test]
fn a_sixth_seeded_xls_reader_family_is_refused_at_both_sizes() {
    assert_refused_at_both_sizes(|records| {
        let mut bytes = xls_reader_seeded(records);
        bytes[7] ^= 1;
        bytes
    });
}

#[test]
fn a_seventh_seeded_xls_reader_family_is_refused_before_later_sheets() {
    let sheet = |offset: usize| {
        let mut body = u32::try_from(offset).unwrap().to_le_bytes().to_vec();
        body.extend([0, 0, 1, 0, b's']);
        record(0x0085, &body)
    };
    let start = record(0x0809, &[0, 6, 5, 0]);
    let end = record(0x000A, &[]);
    let filler = record(0x0042, &[]);
    let strings = record(0x00FC, &[1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, b'a']);
    let (listed, run) = (16, 10_000);
    let block = start.len() + (listed + 1) * sheet(0).len() + strings.len() + end.len();
    let mut stream = start.clone();
    for index in 0..listed {
        stream.extend(sheet(block + index * filler.len()));
    }
    stream.extend(sheet(block + run * filler.len() + end.len()));
    stream.extend(strings);
    stream.extend(&end);
    stream.extend(filler.repeat(run));
    stream.extend(&end);
    stream.extend(record(0x00FD, &[0, 0, 0, 0, 0, 0, 9, 0, 0, 0]));
    stream.extend(&end);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.xls");
    std::fs::write(&path, container(&stream)).unwrap();
    let error = check(&path, u64::MAX).unwrap_err();
    assert!(error.to_string().contains("overlap"), "{error}");
}
