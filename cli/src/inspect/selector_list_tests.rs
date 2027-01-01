use super::*;
use std::path::Path;

#[test]
fn the_inspect_refusal_lists_exactly_the_extensions_that_take_a_selector() {
    let message = check_selector(Path::new("d.csv"), InputFormat::Csv).unwrap_err();
    assert_eq!(
        crate::fanout::selector_list_tests::listed_extensions(&message),
        crate::fanout::selector_list_tests::extensions_taking_a_selector()
            .into_iter()
            .filter(|extension| {
                InputFormat::from_extension(extension).is_some_and(|format| {
                    format.family() != iqleb_core::Family::Presentation
                        && !crate::fanout::is_collection(format)
                })
            })
            .collect(),
        "{message}"
    );
}
