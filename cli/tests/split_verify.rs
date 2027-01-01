use crate::common;

use common::{convert_in as run, stderr_of, stdout_of, write_file};

const TABLE: &str = "id,city\n1,Paris\n2,Aleppo\n3,Paris\n4,\n5,Aleppo\n";

#[test]
fn both_levels_pass_on_both_splits() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "in.csv", TABLE);
    for split in [&["--split-rows=2"][..], &["--split-by", "city"]] {
        for level in ["counts", "values"] {
            let verify = format!("--verify={level}");
            let args = ["in.csv", "--to", "xlsx", "--json", "--overwrite", &verify];
            let output = run(dir.path(), &[&args[..], split].concat());
            assert!(output.status.success(), "{}", stdout_of(&output));
            let summary: serde_json::Value = serde_json::from_str(&stdout_of(&output)).unwrap();
            let result = &summary["results"][0];
            assert_eq!(result["verification"], level, "{split:?}");
            assert_eq!(result["sheets"].as_array().unwrap().len(), 3);
        }
    }
}

#[test]
fn the_value_check_of_a_plain_workbook_stays_refused() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "in.csv", TABLE);
    let output = run(dir.path(), &["in.csv", "--to", "xlsx", "--verify=values"]);
    assert_eq!(output.status.code(), Some(1));
    let message = stderr_of(&output);
    assert!(message.contains("can only check Parquet"), "{message}");
}

#[test]
fn a_batch_verifies_each_split() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "a.csv", TABLE);
    write_file(dir.path(), "b.csv", TABLE);
    let args = ["a.csv", "b.csv", "--to", "xlsx", "--verify", "--split-by"];
    let output = run(dir.path(), &[&args[..], &["city"]].concat());
    assert!(output.status.success(), "{}", stderr_of(&output));
}
