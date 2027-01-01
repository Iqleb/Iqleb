use crate::common;
use crate::common::to_plain_text;

use std::fs;

use common::write_file;

const CASES: &[(&str, &str, &str)] = &[
    (
        "indented continuation",
        "Use `git commit\n    -m \"msg\"` now.\n",
        "Use git commit -m \"msg\" now.\n",
    ),
    ("two spaces", "a `\n  x ` b\n", "a x b\n"),
    ("tab continuation", "a `b\n\tc` d\n", "a b c d\n"),
    ("one line run", "a `a   b` c\n", "a a   b c\n"),
    (
        "later line keeps its own leading space after the first",
        "a ` b\n  c ` d\n",
        "a b c d\n",
    ),
    ("double backticks", "a ``b\n  c`` d\n", "a b c d\n"),
    ("all spaces kept", "a ` \n` b\n", "a    b\n"),
    ("block quote", "> a `b\n>     c` d\n", "a b c d\n"),
    ("list item", "- a `b\n    c` d\n", "• a b c d\n"),
    ("lazy continuation", "> a `b\n   c` d\n", "a b c d\n"),
    (
        "fenced block keeps spaces",
        "```\na\n    b\n```\n",
        "a\n    b\n",
    ),
];

#[test]
fn code_span_continuation_lines_lose_their_indentation() {
    let directory = tempfile::tempdir().expect("tempdir");
    for (index, (name, markdown, expected)) in CASES.iter().enumerate() {
        let source = write_file(directory.path(), &format!("span-{index}.md"), markdown);
        let output = directory.path().join(format!("span-{index}.txt"));
        to_plain_text(&source, &output).expect("conversion");
        assert_eq!(
            fs::read_to_string(&output).expect("output"),
            *expected,
            "{name}"
        );
    }
}
