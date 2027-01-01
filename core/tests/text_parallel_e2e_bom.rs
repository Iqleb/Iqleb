use std::fs;
use std::path::Path;

use crate::text_parallel_e2e::support::*;

const BOM: &str = "\u{feff}";

fn count_bom_bytes(path: &Path) -> usize {
    fs::read(path)
        .unwrap()
        .windows(3)
        .filter(|w| *w == [0xEF, 0xBB, 0xBF])
        .count()
}

fn bom_rows(prefix: &str, rows: usize, separator: &str, newline: &str) -> String {
    let mut text = String::from(prefix);
    for i in 1..=rows {
        let bom = if i % 2 == 0 { BOM } else { "" };
        text.push_str(&format!("{bom}r{i}{separator}xxxx{i}{newline}"));
    }
    text
}

fn assert_bom_parity(test_name: &str, file_name: &str, content: &str, bom_cells: usize) {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join(file_name);
    fs::write(&input, content).unwrap();
    let sequential_out = dir.path().join("sequential.json");
    run_child(test_name, FORCE_SEQUENTIAL, &input, &sequential_out, None);
    assert_eq!(count_bom_bytes(&sequential_out), bom_cells);
    let expected = fs::read(&sequential_out).unwrap();
    for chunk in (64..=128).step_by(7) {
        let chunk = chunk.to_string();
        let env = [
            ("IQLEB_TEXT_PARALLEL_MIN_BYTES", "1"),
            ("IQLEB_TEXT_PARALLEL_CHUNK_BYTES", chunk.as_str()),
            ("IQLEB_TEXT_PARALLEL_JOBS", "4"),
        ];
        let parallel_out = dir.path().join(format!("parallel-{chunk}.json"));
        if !run_parallel_child(test_name, &env, &input, &parallel_out, None) {
            return;
        }
        assert_eq!(
            fs::read(&parallel_out).unwrap(),
            expected,
            "chunk size {chunk}"
        );
    }
}

#[test]
fn a_non_leading_bom_survives_every_parallel_chunk_boundary() {
    if is_child() {
        child_convert();
        return;
    }
    let content = bom_rows("id,name\n", 400, ",", "\n");
    assert_bom_parity(
        "text_parallel_e2e_bom::a_non_leading_bom_survives_every_parallel_chunk_boundary",
        "rows.csv",
        &content,
        200,
    );
}

#[test]
fn a_bom_leading_a_crlf_tab_separated_record_survives_the_parallel_reader() {
    if is_child() {
        child_convert();
        return;
    }
    let name = "text_parallel_e2e_bom::a_bom_leading_a_crlf_tab_separated_record_survives_the_parallel_reader";
    for (file_name, newline) in [("lf.tsv", "\n"), ("crlf.tsv", "\r\n")] {
        let tab = bom_rows(&format!("id\tname{newline}"), 300, "\t", newline);
        assert_bom_parity(name, file_name, &tab, 150);
    }
}

#[test]
fn a_quoted_bom_cell_and_a_bom_only_cell_survive_the_parallel_reader() {
    if is_child() {
        child_convert();
        return;
    }
    let name =
        "text_parallel_e2e_bom::a_quoted_bom_cell_and_a_bom_only_cell_survive_the_parallel_reader";
    let mut quoted = String::from("id,name\n");
    for i in 1..=300 {
        match i % 3 {
            0 => quoted.push_str(&format!("\"{BOM}r{i}\",xxxx{i}\n")),
            1 => quoted.push_str(&format!("r{i},{BOM}\n")),
            _ => quoted.push_str(&format!("r{i},xxxx{i}\n")),
        }
    }
    assert_bom_parity(name, "quoted.csv", &quoted, 200);
}

#[test]
fn a_leading_bom_is_stripped_in_both_readers_and_a_doubled_one_matches() {
    if is_child() {
        child_convert();
        return;
    }
    let name = "text_parallel_e2e_bom::a_leading_bom_is_stripped_in_both_readers_and_a_doubled_one_matches";
    let single = bom_rows(&format!("{BOM}id,name\n"), 300, ",", "\n");
    assert_bom_parity(name, "single.csv", &single, 150);
    let double = bom_rows(&format!("{BOM}{BOM}id,name\n"), 300, ",", "\n");
    assert_bom_parity(name, "double.csv", &double, 450);
}

#[test]
fn a_bom_after_a_sep_directive_and_in_typed_columns_matches_between_readers() {
    if is_child() {
        child_convert();
        return;
    }
    let name = "text_parallel_e2e_bom::a_bom_after_a_sep_directive_and_in_typed_columns_matches_between_readers";
    let directive = bom_rows(&format!("{BOM}sep=;\nid;name\n"), 300, ";", "\n");
    assert_bom_parity(name, "directive.csv", &directive, 150);
    let mut typed = String::from("id,qty\n");
    for i in 1..=300 {
        let bom = if i == 2 || i > 100 && i % 2 == 0 {
            BOM
        } else {
            ""
        };
        typed.push_str(&format!("{bom}{i},{i}\n"));
    }
    assert_bom_parity(name, "typed.csv", &typed, 101);
}
