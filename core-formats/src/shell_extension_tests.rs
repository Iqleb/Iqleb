use crate::*;

#[test]
fn only_ts_is_excluded_from_the_shell() {
    let excluded: Vec<&str> = INPUT_EXTENSIONS
        .iter()
        .copied()
        .filter(|ext| !shell_input_extensions().any(|listed| listed == *ext))
        .collect();
    assert_eq!(excluded, SHELL_EXCLUDED_EXTENSIONS);
    assert_eq!(excluded, ["ts"]);
}
