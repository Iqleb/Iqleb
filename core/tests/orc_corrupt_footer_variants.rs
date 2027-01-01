use crate::common::options::options_for;
use crate::orc_support_files::{copy_to, fixture_path};
use iqleb_core::{convert, OutputFormat};

const REFUSALS: [(&str, &str); 6] = [
    (
        "root_not_a_struct.orc",
        "root type is a struct; this file's root is int",
    ),
    ("subtype_out_of_range.orc", "could not decode"),
    ("list_without_item.orc", "could not decode"),
    ("stripe_one_encoding_short.orc", "could not decode"),
    ("stripe_no_encodings.orc", "could not decode"),
    ("struct_without_names.orc", "could not decode"),
];

fn refusal_of(name: &str) -> String {
    let dir = tempfile::tempdir().unwrap();
    let orc = copy_to(dir.path(), &fixture_path("orc-damaged-columns", name));
    let options = options_for(OutputFormat::Csv);
    convert(&orc, &dir.path().join("out.csv"), &options, |_| {})
        .expect_err("the corrupt footer must be refused")
        .to_string()
}

#[test]
fn corrupt_footers_that_reached_library_assertions_are_refused_with_a_file_sentence() {
    for (name, sentence) in REFUSALS {
        let message = refusal_of(name);
        assert!(message.contains(sentence), "{name}: {message}");
        assert!(!message.contains("internal error"), "{name}: {message}");
    }
}
