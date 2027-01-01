use super::*;
use std::collections::BTreeSet;
use std::path::Path;

pub(crate) fn listed_extensions(message: &str) -> BTreeSet<String> {
    message
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '.'))
        .filter(|token| token.len() > 1 && token.starts_with('.'))
        .map(|token| {
            token
                .trim_start_matches('.')
                .trim_end_matches('.')
                .to_string()
        })
        .collect()
}

pub(crate) fn extensions_taking_a_selector() -> BTreeSet<String> {
    iqleb_core::INPUT_EXTENSIONS
        .iter()
        .filter(|extension| {
            let format = InputFormat::from_extension(extension).unwrap();
            format.has_sheets()
                || is_collection(format)
                || matches!(format.family(), Family::Image | Family::Presentation)
                || format == InputFormat::Pdf
        })
        .map(|extension| extension.to_string())
        .collect()
}

#[test]
fn the_refusal_lists_exactly_the_extensions_that_take_a_selector() {
    let message =
        check_selector(Path::new("d.csv"), (InputFormat::Csv, None), "--page").unwrap_err();
    assert_eq!(
        listed_extensions(&message),
        extensions_taking_a_selector(),
        "{message}"
    );
    for extension in ["png", "ttc", "otc"] {
        assert!(
            listed_extensions(&message).contains(extension),
            "{extension}: {message}"
        );
    }
}
