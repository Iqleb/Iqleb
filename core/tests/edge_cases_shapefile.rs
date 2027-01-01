use iqleb_core::{convert, inspect, ConvertOptions, IqlebError, OutputFormat};

use crate::common::cut_file::assert_cut_is_seen;

#[derive(Clone)]
struct Set {
    shp: Vec<u8>,
    shx: Vec<u8>,
    dbf: Vec<u8>,
}

fn header(length: usize) -> Vec<u8> {
    let mut bytes = vec![0u8; 100];
    bytes[0..4].copy_from_slice(&9994i32.to_be_bytes());
    bytes[24..28].copy_from_slice(&((length / 2) as i32).to_be_bytes());
    bytes[28..32].copy_from_slice(&1000i32.to_le_bytes());
    bytes[32..36].copy_from_slice(&1i32.to_le_bytes());
    bytes
}

fn sample() -> Set {
    let mut shp = header(128);
    shp.extend_from_slice(&1i32.to_be_bytes());
    shp.extend_from_slice(&10i32.to_be_bytes());
    shp.extend_from_slice(&1i32.to_le_bytes());
    shp.extend_from_slice(&1.0f64.to_le_bytes());
    shp.extend_from_slice(&2.0f64.to_le_bytes());
    let mut shx = header(108);
    shx.extend_from_slice(&50i32.to_be_bytes());
    shx.extend_from_slice(&10i32.to_be_bytes());
    let mut dbf = vec![0u8; 32];
    dbf[0] = 0x03;
    dbf[1..4].copy_from_slice(&[26, 1, 1]);
    dbf[4..8].copy_from_slice(&1u32.to_le_bytes());
    dbf[8..10].copy_from_slice(&65u16.to_le_bytes());
    dbf[10..12].copy_from_slice(&2u16.to_le_bytes());
    dbf[29] = 0x03;
    let mut column = [0u8; 32];
    column[0] = b'n';
    column[11] = b'C';
    column[16] = 1;
    dbf.extend_from_slice(&column);
    dbf.extend_from_slice(b"\r x\x1a");
    Set { shp, shx, dbf }
}

fn outcome(set: &Set) -> (Option<IqlebError>, Result<u64, IqlebError>) {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("case.shp");
    std::fs::write(&input, &set.shp).unwrap();
    std::fs::write(dir.path().join("case.shx"), &set.shx).unwrap();
    std::fs::write(dir.path().join("case.dbf"), &set.dbf).unwrap();
    let inspected = inspect(&input, None).err();
    let output = dir.path().join("converted.csv");
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        ..Default::default()
    };
    let converted = convert(&input, &output, &options, |_| {}).map(|report| report.rows);
    let files = std::fs::read_dir(dir.path()).unwrap().count();
    assert_eq!(files, 3 + usize::from(converted.is_ok()), "stray file");
    for error in inspected.iter().chain(converted.as_ref().err()) {
        assert!(!error.to_string().contains("panic"), "{error}");
    }
    (inspected, converted)
}

fn assert_refused(set: &Set) {
    let (_, converted) = outcome(set);
    assert!(converted.is_err());
}

fn patched(base: &[u8], at: usize, value: &[u8]) -> Vec<u8> {
    let mut bytes = base.to_vec();
    bytes[at..at + value.len()].copy_from_slice(value);
    bytes
}

fn with_shp(at: usize, value: &[u8]) -> Set {
    let mut set = sample();
    set.shp = patched(&set.shp, at, value);
    set
}

#[test]
fn a_whole_set_converts_one_row() {
    let (inspected, converted) = outcome(&sample());
    assert!(inspected.is_none());
    assert_eq!(converted.unwrap(), 1);
}

#[test]
fn every_truncation_of_the_shape_file_is_refused() {
    let whole = sample();
    for length in 0..whole.shp.len() {
        let mut set = whole.clone();
        set.shp.truncate(length);
        assert_refused(&set);
    }
}

#[test]
fn every_truncation_of_the_index_is_refused() {
    let whole = sample();
    for length in 0..whole.shx.len() {
        let mut set = whole.clone();
        set.shx.truncate(length);
        assert_refused(&set);
    }
}

#[test]
fn a_truncated_attribute_table_is_refused_unless_only_its_end_mark_is_lost() {
    let whole = sample();
    for length in 0..whole.dbf.len() {
        let mut set = whole.clone();
        set.dbf.truncate(length);
        let (_, converted) = outcome(&set);
        assert_cut_is_seen("dbf", &whole.dbf, length, converted.is_err());
    }
}

#[test]
fn a_wrong_file_code_version_or_shape_type_is_refused() {
    assert_refused(&with_shp(0, &0i32.to_be_bytes()));
    assert_refused(&with_shp(28, &999i32.to_le_bytes()));
    for kind in [2i32, 31, -1, i32::MAX] {
        assert_refused(&with_shp(32, &kind.to_le_bytes()));
        assert_refused(&with_shp(108, &kind.to_le_bytes()));
    }
}

#[test]
fn impossible_lengths_and_offsets_are_refused() {
    for length in [-1i32, 0, i32::MAX, i32::MIN] {
        assert_refused(&with_shp(104, &length.to_be_bytes()));
        for at in [100, 104] {
            let mut set = sample();
            set.shx = patched(&set.shx, at, &length.to_be_bytes());
            assert_refused(&set);
        }
    }
    for length in [-1i32, i32::MAX] {
        let _ = outcome(&with_shp(24, &length.to_be_bytes()));
    }
}

#[test]
fn non_finite_coordinates_return_a_clean_result() {
    for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let _ = outcome(&with_shp(112, &value.to_le_bytes()));
    }
}

#[test]
fn a_record_count_that_disagrees_with_the_index_is_refused() {
    for count in [0u32, 2, u32::MAX] {
        let mut set = sample();
        set.dbf = patched(&set.dbf, 4, &count.to_le_bytes());
        assert_refused(&set);
    }
}

#[test]
fn a_damaged_attribute_layout_is_refused() {
    for value in [0u16, 1, u16::MAX] {
        for at in [8, 10] {
            let mut set = sample();
            set.dbf = patched(&set.dbf, at, &value.to_le_bytes());
            assert_refused(&set);
        }
    }
}

#[test]
fn a_missing_sidecar_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("case.shp");
    std::fs::write(&input, sample().shp).unwrap();
    assert!(inspect(&input, None).is_err());
}
