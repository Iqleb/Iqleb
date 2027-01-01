use crate::common::options::options_for;
use crate::common::parquet_footer::{
    file_with_nested_levels, file_with_sibling_columns, file_with_unterminated_groups,
    footer_with_nested_groups, Level,
};
use iqleb_core::{convert, inspect, OutputFormat};

const SMALL_STACK: usize = 256 * 1024;
const WORKER_STACK: usize = 2 * 1024 * 1024;

fn on_stack<T: Send + 'static>(stack: usize, work: impl FnOnce() -> T + Send + 'static) -> T {
    std::thread::Builder::new()
        .stack_size(stack)
        .spawn(work)
        .expect("spawn child thread")
        .join()
        .expect("child thread panicked")
}

fn kinds_of(stack: usize, bytes: Vec<u8>) -> (Option<&'static str>, Option<&'static str>) {
    on_stack(stack, move || {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("in.parquet");
        std::fs::write(&input, bytes).unwrap();
        let inspected = inspect(&input, None).err().map(|e| e.kind());
        let options = options_for(OutputFormat::Csv);
        let converted = convert(&input, &dir.path().join("out.csv"), &options, |_| {})
            .err()
            .map(|e| e.kind());
        (inspected, converted)
    })
}

fn assert_too_deep_on(stack: usize, bytes: Vec<u8>) {
    assert_eq!(
        kinds_of(stack, bytes),
        (Some("schema-too-deep"), Some("schema-too-deep"))
    );
}

fn assert_too_deep(bytes: Vec<u8>) {
    assert_too_deep_on(WORKER_STACK, bytes);
}

fn assert_too_deep_without_recursing(bytes: Vec<u8>) {
    assert_too_deep_on(SMALL_STACK, bytes);
}

fn assert_accepted(bytes: Vec<u8>) {
    assert_eq!(kinds_of(WORKER_STACK, bytes), (None, None));
}

fn repeated(level: Level, count: usize) -> Vec<Level> {
    vec![level; count]
}

#[test]
fn nested_structs_past_the_limit_are_refused_without_recursing() {
    assert_too_deep(footer_with_nested_groups(33));
    for depth in [100, 10_000, 100_000] {
        assert_too_deep_without_recursing(footer_with_nested_groups(depth));
    }
}

#[test]
fn nested_lists_past_the_limit_are_refused_without_recursing() {
    assert_too_deep(file_with_nested_levels(&repeated(Level::List, 33)));
    for depth in [100, 10_000, 100_000] {
        assert_too_deep_without_recursing(file_with_nested_levels(&repeated(Level::List, depth)));
    }
}

#[test]
fn nested_maps_past_the_limit_are_refused_without_recursing() {
    assert_too_deep(file_with_nested_levels(&repeated(Level::Map, 33)));
    for depth in [100, 10_000, 100_000] {
        assert_too_deep_without_recursing(file_with_nested_levels(&repeated(Level::Map, depth)));
    }
}

#[test]
fn structs_at_the_limit_are_accepted() {
    assert_accepted(footer_with_nested_groups(31));
    assert_accepted(footer_with_nested_groups(32));
}

#[test]
fn lists_at_the_limit_are_accepted() {
    assert_accepted(file_with_nested_levels(&repeated(Level::List, 31)));
    assert_accepted(file_with_nested_levels(&repeated(Level::List, 32)));
}

#[test]
fn maps_at_the_limit_are_accepted() {
    assert_accepted(file_with_nested_levels(&repeated(Level::Map, 32)));
}

#[test]
fn a_struct_holding_lists_is_refused_exactly_where_the_column_nests_past_the_limit() {
    let mut accepted = vec![Level::Struct];
    accepted.extend(repeated(Level::List, 31));
    assert_accepted(file_with_nested_levels(&accepted));
    let mut refused = vec![Level::Struct];
    refused.extend(repeated(Level::List, 32));
    assert_too_deep(file_with_nested_levels(&refused));
}

fn refusal_message(bytes: Vec<u8>) -> String {
    on_stack(WORKER_STACK, move || {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("in.parquet");
        std::fs::write(&input, bytes).unwrap();
        inspect(&input, None).unwrap_err().to_string()
    })
}

#[test]
fn the_refusal_names_the_top_level_column_that_nests_too_deep() {
    assert_eq!(
        refusal_message(footer_with_nested_groups(100)),
        "Column 'g0' nests deeper than Iqleb can safely process (past 32 levels) \u{2014} this is more likely a crafted or corrupted file than a real export."
    );
}

#[test]
fn many_sibling_columns_are_not_mistaken_for_one_deep_schema() {
    assert_accepted(file_with_sibling_columns(200, 1));
    assert_accepted(file_with_sibling_columns(200, 3));
    assert_accepted(file_with_sibling_columns(1_000, 30));
}

#[test]
fn a_leaf_closing_several_groups_at_once_is_followed_by_a_sibling_at_the_right_depth() {
    assert_accepted(file_with_sibling_columns(2, 31));
    assert_accepted(file_with_sibling_columns(2, 32));
}

#[test]
fn a_deep_column_after_shallow_siblings_is_still_refused_and_named() {
    let message = refusal_message(file_with_sibling_columns(1, 100));
    assert!(
        message.starts_with("Column 'c0g0' nests deeper"),
        "{message}"
    );
}

#[test]
fn the_last_schema_element_is_counted_when_it_is_the_one_that_passes_the_limit() {
    assert_too_deep(file_with_unterminated_groups(65));
}

#[test]
fn the_last_schema_element_one_short_of_the_limit_is_not_refused_as_too_deep() {
    let (inspected, converted) = kinds_of(WORKER_STACK, file_with_unterminated_groups(64));
    assert_ne!(inspected, Some("schema-too-deep"));
    assert_ne!(converted, Some("schema-too-deep"));
}
