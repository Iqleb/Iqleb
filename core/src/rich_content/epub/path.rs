use crate::document_security::{SafetyCode, SafetyError};

#[cfg(test)]
thread_local! {
    pub(super) static REFERENCE_BYTES_RESOLVED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Target {
    External,
    SameDocument,
    Part(String),
}

pub(super) fn has_scheme(value: &str) -> bool {
    let mut characters = value.chars();
    characters
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic())
        && value.split_once(':').is_some_and(|(scheme, _)| {
            scheme
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '.' | '-'))
        })
}

pub(super) fn directory_of(part: &str) -> &str {
    part.rsplit_once('/').map_or("", |(directory, _)| directory)
}

pub(super) fn resolve(base_directory: &str, reference: &str) -> Result<Target, SafetyError> {
    #[cfg(test)]
    REFERENCE_BYTES_RESOLVED.set(REFERENCE_BYTES_RESOLVED.get() + reference.len());
    let reference = reference.trim();
    if reference.is_empty() || reference.starts_with('#') {
        return Ok(Target::SameDocument);
    }
    if has_scheme(reference) || reference.starts_with("//") {
        return Ok(Target::External);
    }
    let without_fragment = reference.split(['#', '?']).next().unwrap_or_default();
    let decoded = percent_decode(without_fragment)?;
    if decoded.contains('\\') || decoded.contains('\0') {
        return Err(unsafe_path(reference));
    }
    let (rooted, relative) = match decoded.strip_prefix('/') {
        Some(rest) => (true, rest),
        None => (false, decoded.as_str()),
    };
    let mut components: Vec<&str> = if rooted || base_directory.is_empty() {
        Vec::new()
    } else {
        base_directory.split('/').collect()
    };
    for component in relative.split('/') {
        match component {
            "" | "." => {}
            ".." => {
                if components.pop().is_none() {
                    return Err(unsafe_path(reference));
                }
            }
            other => components.push(other),
        }
    }
    if components.is_empty() {
        return Ok(Target::SameDocument);
    }
    Ok(Target::Part(components.join("/")))
}

fn unsafe_path(reference: &str) -> SafetyError {
    SafetyError::target(
        SafetyCode::UnsafePath,
        "epub-path",
        reference,
        "the reference leaves the EPUB package or is not a plain relative path",
    )
}

fn percent_decode(value: &str) -> Result<String, SafetyError> {
    let bytes = value.as_bytes();
    let mut output = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            let pair = bytes
                .get(index + 1..index + 3)
                .and_then(|pair| std::str::from_utf8(pair).ok())
                .and_then(|pair| u8::from_str_radix(pair, 16).ok());
            match pair {
                Some(byte) => {
                    output.push(byte);
                    index += 3;
                }
                None => {
                    output.push(b'%');
                    index += 1;
                }
            }
        } else {
            output.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(output).map_err(|_| unsafe_path(value))
}
