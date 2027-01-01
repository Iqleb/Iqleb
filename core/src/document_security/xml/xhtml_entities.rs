use pulldown_cmark::{Event, Parser};

pub(crate) fn xhtml_entity(name: &str) -> Option<String> {
    if name.is_empty()
        || name.len() > 32
        || !name.bytes().all(|byte| byte.is_ascii_alphanumeric())
        || name.as_bytes()[0].is_ascii_digit()
    {
        return None;
    }
    let reference = format!("&{name};");
    let decoded = Parser::new(&reference)
        .filter_map(|event| match event {
            Event::Text(text) => Some(text.into_string()),
            _ => None,
        })
        .collect::<String>();
    (decoded != reference).then_some(decoded)
}

pub(crate) fn reference_text(name: &str) -> Option<String> {
    if let Some(number) = name.strip_prefix('#') {
        let code = match number.strip_prefix(['x', 'X']) {
            Some(hex) => u32::from_str_radix(hex, 16).ok()?,
            None => number.parse().ok()?,
        };
        return char::from_u32(code).map(String::from);
    }
    quick_xml::escape::resolve_predefined_entity(name).map(str::to_owned)
}
