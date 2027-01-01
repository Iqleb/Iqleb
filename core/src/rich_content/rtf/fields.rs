fn tokens(instruction: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    let mut started = false;
    for character in instruction.chars() {
        match character {
            '"' => {
                quoted = !quoted;
                started = true;
            }
            character if character.is_whitespace() && !quoted => {
                if started {
                    tokens.push(std::mem::take(&mut current));
                    started = false;
                }
            }
            character => {
                current.push(character);
                started = true;
            }
        }
    }
    if started {
        tokens.push(current);
    }
    tokens
}

pub(super) fn hyperlink_target(instruction: &str) -> Option<String> {
    let mut tokens = tokens(instruction).into_iter();
    if !tokens.next()?.eq_ignore_ascii_case("HYPERLINK") {
        return None;
    }
    let mut address = None;
    let mut fragment = None;
    while let Some(token) = tokens.next() {
        if !token.starts_with('\\') {
            address.get_or_insert(token);
        } else if token.eq_ignore_ascii_case("\\l") {
            fragment = tokens.next();
        } else if ["\\o", "\\t", "\\m"]
            .iter()
            .any(|switch| token.eq_ignore_ascii_case(switch))
        {
            tokens.next();
        }
    }
    Some(match (address, fragment) {
        (Some(address), Some(fragment)) => format!("{address}#{fragment}"),
        (Some(address), None) => address,
        (None, Some(fragment)) => format!("#{fragment}"),
        (None, None) => String::new(),
    })
}
