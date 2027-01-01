use crate::common::{run_on, run_on_two, stderr_of, write_file};

const CATALOG: &str =
    "<catalog><book id=\"1\"><t>A</t></book><book id=\"2\"><t>B</t></book></catalog>";
const FEED: &str = "<rss><channel><item><t>A</t></item><item><t>B</t></item></channel></rss>";

#[test]
fn a_record_flag_names_the_record_element_like_table() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "feed.xml", FEED);
    for flag in ["--record", "--table", "--sheet"] {
        let output = dir
            .path()
            .join(format!("{}.csv", flag.trim_start_matches('-')));
        let result = run_on_two(
            &["convert", flag, "item", "--to", "csv", "-o"],
            &output,
            &input,
        );
        assert!(result.status.success(), "{}", stderr_of(&result));
        assert_eq!(std::fs::read_to_string(&output).unwrap(), "t\nA\nB\n");
    }
}

#[test]
fn the_single_root_child_needs_no_flag() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "catalog.xml", CATALOG);
    let output = dir.path().join("catalog.csv");
    let result = run_on_two(&["convert", "--to", "csv", "-o"], &output, &input);
    assert!(result.status.success(), "{}", stderr_of(&result));
    assert_eq!(
        std::fs::read_to_string(&output).unwrap(),
        "@id,t\n1,A\n2,B\n"
    );
}

#[test]
fn a_record_that_matches_nothing_lists_what_was_found() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "feed.xml", FEED);
    let result = run_on(&["convert", "--record", "entry", "--to", "csv"], &input);
    assert!(!result.status.success());
    let message = stderr_of(&result);
    assert!(message.contains("no 'entry' record element"), "{message}");
    assert!(
        message.contains("channel") && message.contains("item"),
        "{message}"
    );
}

#[test]
fn list_tables_lists_the_record_elements() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "feed.xml", FEED);
    let result = run_on(&["inspect", "--list-tables"], &input);
    assert!(result.status.success(), "{}", stderr_of(&result));
    let listing = String::from_utf8_lossy(&result.stdout);
    assert!(
        listing.contains("channel") && listing.contains("item"),
        "{listing}"
    );
}

#[test]
fn record_all_writes_one_output_per_listed_element() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "feed.xml", FEED);
    let result = run_on(&["convert", "--record", "all", "--to", "csv"], &input);
    assert!(result.status.success(), "{}", stderr_of(&result));
    assert!(dir.path().join("feed-item.csv").exists());
}
