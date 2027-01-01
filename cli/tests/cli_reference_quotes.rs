use crate::common::{run_on, stderr_of, write_file};
use std::path::Path;

fn cli_reference() -> String {
    std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/reference/cli.md"))
        .expect("read cli.md")
}

#[test]
fn the_combine_verify_error_quoted_in_cli_md_is_the_one_the_parser_prints() {
    let dir = tempfile::tempdir().expect("tempdir");
    let input = write_file(dir.path(), "data.csv", "a,b\n1,2\n");

    let output = run_on(&["convert", "--combine", "--verify"], &input);

    assert_eq!(output.status.code(), Some(2));
    let sentence = "the argument '--combine' cannot be used with '--verify[=<LEVEL>]'";
    assert!(
        stderr_of(&output).contains(&format!("error: {sentence}")),
        "stderr: {}",
        stderr_of(&output)
    );
    assert!(cli_reference().contains(&format!("`error: {sentence}` and exit `2`")));
}
