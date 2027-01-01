use iqleb_core::{convert, IqlebError, OutputFormat};

use crate::common::{error_fields::refuse, options::options_for, write_file};

fn refusal(name: &str, body: &str) -> IqlebError {
    let dir = tempfile::tempdir().unwrap();
    refuse(dir.path(), name, body.as_bytes(), OutputFormat::Csv)
}

fn assert_refused_with(name: &str, body: &str, sentence: &str) {
    let message = refusal(name, body).to_string();
    assert!(message.contains(sentence), "{body:?}: {message}");
    assert!(
        !message.contains("number out of range"),
        "{body:?}: {message}"
    );
}

#[test]
fn a_jsonl_duplicate_key_beside_an_out_of_range_number_is_reported() {
    assert_refused_with(
        "a.jsonl",
        "{\"a\":[{\"id\":1,\"id\":2,\"b\":[-1e400]}]}\n",
        "duplicate key 'a.id' in record at line 1, col 34",
    );
    assert_refused_with(
        "b.jsonl",
        "{\"a\":{\"id\":{\"x\":1},\"id\":false,\"b\":[1e400]}}\n",
        "duplicate key 'a.id' in record at line 1, col 42",
    );
    assert_refused_with(
        "c.jsonl",
        "{\"a\":1}\n{\"a\":1e400,\"a\":2}\n",
        "duplicate key 'a' in record at line 2, col 17",
    );
}

#[test]
fn a_json_duplicate_key_beside_an_out_of_range_number_is_reported() {
    assert_refused_with(
        "a.json",
        "[{\"a\":[{\"id\":1,\"id\":2,\"b\":[-1e400]}]}]",
        "duplicate key 'a.id' in record at line 1, col 35",
    );
    assert_refused_with(
        "b.json",
        "[\n{\"a\":1e400,\n\"a\":2}]",
        "duplicate key 'a' in record at line 3, col 6",
    );
}

#[test]
fn a_syntax_fault_after_an_out_of_range_number_is_reported() {
    assert_refused_with("a.jsonl", "{\"a\":1e400,\"b\":}\n", "line 1, col 16");
    assert_refused_with("b.json", "[{\"a\":1e400,\"b\":}]", "line 1, col 17");
}

#[test]
fn a_key_that_reads_like_the_overflow_text_does_not_change_the_sentence() {
    let message = refusal(
        "a.jsonl",
        "{\"number out of range\":1,\"number out of range\":2,\"b\":1e400}\n",
    )
    .to_string();
    assert!(
        message.contains("duplicate key 'number out of range' in record at line 1, col 59"),
        "{message}"
    );
}

#[test]
fn an_out_of_range_number_without_a_fault_still_converts() {
    let dir = tempfile::tempdir().unwrap();
    for (name, body) in [
        ("a.jsonl", "{\"a\":[{\"id\":1,\"b\":[-1e400]}]}\n"),
        ("b.json", "[{\"a\":[{\"id\":1,\"b\":[1e400]}]}]"),
    ] {
        let path = write_file(dir.path(), name, body);
        let options = options_for(OutputFormat::Csv);
        convert(&path, &path.with_extension("out.csv"), &options, |_| {}).unwrap();
    }
}
