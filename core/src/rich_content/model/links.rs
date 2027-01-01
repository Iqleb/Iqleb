pub(crate) fn is_same_document_fragment(target: &str) -> bool {
    target.strip_prefix('#').is_some_and(|fragment| {
        !fragment.is_empty()
            && !fragment.chars().any(|character| {
                character.is_whitespace()
                    || character.is_control()
                    || matches!(character, '#' | '<' | '>' | '\\' | '|' | '"')
            })
    })
}

pub(crate) fn strip_link_scheme<'a>(target: &'a str, prefix: &str) -> Option<&'a str> {
    target
        .get(..prefix.len())
        .filter(|head| head.eq_ignore_ascii_case(prefix))
        .map(|_| &target[prefix.len()..])
}
