use super::support::*;
use super::*;

#[test]
fn large_csv_plan_starts_after_the_parsed_header() {
    for header in ["\nid,name\n", "\u{feff}\r\n\n\r\"first\ncolumn\",name\n"] {
        let row = format!("1,{}\n", "x".repeat(180));
        let content = format!("{header}{}", row.repeat(50_000));
        let (_dir, path) = write_temp(content.as_bytes());
        let planned = plan_after(&path, true, Some(b','), 0)
            .unwrap()
            .expect("parallel plan");
        assert_eq!(planned.ranges[0].0, header.len() as u64);
        assert_eq!(planned.ranges.last().unwrap().1, content.len() as u64);
        assert!(planned.ranges.windows(2).all(|pair| pair[0].1 == pair[1].0));
        for &(start, _, records_before) in &planned.ranges {
            let rows_before = (start as usize - header.len()) / row.len();
            assert_eq!(records_before, 1 + rows_before, "range at {start}");
        }
    }
}

#[test]
fn plan_excludes_a_leading_bom_with_no_header_to_anchor_to() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("input.jsonl");
    let mut content = vec![0xEFu8, 0xBB, 0xBF];
    for _ in 0..2_000_000u32 {
        content.extend_from_slice(b"line\n");
    }
    std::fs::write(&path, &content).unwrap();
    let chunk_plan = plan_after(&path, false, None, 0)
        .unwrap()
        .expect("plan should trigger");
    assert_eq!(
        chunk_plan.ranges.first().unwrap().0,
        3,
        "first range must start past the 3-byte BOM"
    );
}

#[test]
fn large_csv_plan_starts_after_a_directive_line_and_its_header() {
    let directive = "sep=,\n";
    let header = "id,name\n";
    let row = format!("1,{}\n", "x".repeat(180));
    let content = format!("{directive}{header}{}", row.repeat(50_000));
    let (_dir, path) = write_temp(content.as_bytes());
    let planned = plan_after(&path, true, Some(b','), directive.len() as u64)
        .unwrap()
        .expect("parallel plan");
    let first = (directive.len() + header.len()) as u64;
    assert_eq!(planned.ranges[0].0, first);
    for &(start, _, records_before) in &planned.ranges {
        let rows_before = (start as usize - first as usize) / row.len();
        assert_eq!(records_before, 1 + rows_before, "range at {start}");
    }
}

#[test]
fn plan_declines_a_small_file() {
    let (_dir, path) = write_temp(b"a,b\n1,2\n");
    assert!(plan_after(&path, true, Some(b','), 0).unwrap().is_none());
}

#[test]
fn plan_declines_a_compressed_extension() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("input.csv.gz");
    let big = vec![b'x'; (min_split_bytes() + 1) as usize];
    std::fs::write(&path, &big).unwrap();
    assert!(plan_after(&path, true, Some(b','), 0).unwrap().is_none());
}
