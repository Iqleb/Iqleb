use super::*;
use crate::read::guard::Budget;
use crate::read::sqlite::share_sqlite;

fn padded(text: &[u8], len: usize) -> Vec<u8> {
    let mut out = text.to_vec();
    out.resize(len, b' ');
    out
}

fn member(name: &str, data_records: usize) -> Vec<u8> {
    let mut out = [MEMBER_HEADER, b"00140  "].concat();
    out.extend(DESCRIPTOR_HEADER);
    let descriptor = format!("SAS     {name:<8}SASDATA ");
    out.extend(padded(descriptor.as_bytes(), 80));
    out.extend(padded(b"", 80));
    out.extend([NAMESTR_HEADER, b"0000", b"00000000000000000000  "].concat());
    out.extend(OBS_HEADER);
    out.extend(vec![b'x'; data_records * 80]);
    out
}

fn library(members: &[Vec<u8>]) -> Vec<u8> {
    let mut out = LIBRARY_HEADER.to_vec();
    out.extend(padded(b"SAS     SAS     SASLIB  ", 80));
    out.extend(padded(b"", 80));
    out.extend(members.concat());
    out
}

fn listed(bytes: &[u8]) -> (u64, Vec<(String, u64)>) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("in.xpt");
    std::fs::write(&path, bytes).unwrap();
    let mut input = Input::open(&path, Budget::new(&path, 1 << 30)).unwrap();
    STEPS.with(|steps| steps.set(0));
    let members = members(&mut input).unwrap();
    let found = members
        .iter()
        .map(|member| (member.name.clone(), member.end - member.data_start))
        .collect();
    (STEPS.with(|steps| steps.get()), found)
}

fn xpt_reader_family(seed: usize, n: usize) -> Vec<u8> {
    let members: Vec<_> = (0..n)
        .map(|at| member(&format!("M{at}"), at * seed % 20))
        .collect();
    library(&members)
}

#[test]
fn scan_steps_are_linear_in_the_count() {
    for seed in 0..3 {
        let (small, found) = listed(&xpt_reader_family(seed, 100));
        assert_eq!(found.len(), 100);
        let (large, found) = listed(&xpt_reader_family(seed, 800));
        assert_eq!(found.len(), 800);
        assert!(
            large <= 8 * small + 32 * FIRST_SCAN,
            "seed {seed}: {small} -> {large}"
        );
    }
}

#[test]
fn the_member_list_is_unchanged() {
    let sizes = [0, 1, 7, 8, 9, 23, 24, 25, 30_000, 2];
    let members: Vec<_> = sizes
        .iter()
        .map(|records| member("DATA", *records))
        .collect();
    let (steps, found) = listed(&library(&members));
    let expected: Vec<_> = sizes
        .iter()
        .map(|records| ("DATA".to_string(), *records as u64 * RECORD))
        .collect();
    assert_eq!(found, expected);
    assert!(steps < 4 * 31_000 * RECORD, "{steps}");
}

fn steps_of_a_job_for_every_member(count: usize) -> u64 {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("in.xpt");
    std::fs::write(&path, xpt_reader_family(1, count)).unwrap();
    let _shared = share_sqlite(std::slice::from_ref(&path));
    STEPS.with(|steps| steps.set(0));
    for _ in 0..count {
        let mut input = Input::open(&path, Budget::new(&path, 1 << 30)).unwrap();
        assert_eq!(members(&mut input).unwrap().len(), count);
    }
    STEPS.with(|steps| steps.get())
}

#[test]
fn work_over_every_member_is_linear_in_the_count() {
    let small = steps_of_a_job_for_every_member(100);
    let large = steps_of_a_job_for_every_member(800);
    assert!(small > 0);
    assert!(large <= 8 * small + 32 * FIRST_SCAN, "{small} -> {large}");
}

#[test]
fn a_replaced_file_is_listed_again() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("in.xpt");
    let other = dir.path().join("other.xpt");
    let _shared = share_sqlite(std::slice::from_ref(&path));
    let names = || -> Vec<String> {
        let mut input = Input::open(&path, Budget::new(&path, 1 << 30)).unwrap();
        let members = members(&mut input).unwrap();
        members.iter().map(|member| member.name.clone()).collect()
    };
    std::fs::write(&path, library(&[member("A", 1)])).unwrap();
    assert_eq!(names(), ["A"]);
    let modified = std::fs::metadata(&path).unwrap().modified().unwrap();
    std::fs::write(&other, library(&[member("B", 1)])).unwrap();
    std::fs::File::options()
        .write(true)
        .open(&other)
        .unwrap()
        .set_modified(modified)
        .unwrap();
    std::fs::rename(&other, &path).unwrap();
    assert_eq!(names(), ["B"]);
}
