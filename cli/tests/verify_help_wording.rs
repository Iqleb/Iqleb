use crate::common::{run_args, stdout_of};

#[test]
fn the_verify_help_says_what_the_output_is_compared_with() {
    let output = run_args(&["convert", "--help"]);
    let help = stdout_of(&output);
    let verify = help
        .split("--verify[=<LEVEL>]")
        .nth(1)
        .and_then(|rest| rest.split("--fail-on-loss").next())
        .unwrap();
    let words = verify.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(
        words.contains("match what Iqleb read from the input"),
        "{words}"
    );
    assert!(
        words.contains("cannot show content that Iqleb did not read"),
        "{words}"
    );
    assert!(!words.contains("deleting"), "{words}");
}
