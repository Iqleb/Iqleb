const SEPARATOR: u16 = b';' as u16;
pub(crate) const MAX_UNITS: usize = 32_766;

fn normalized(entry: &[u16]) -> String {
    String::from_utf16_lossy(entry)
        .trim()
        .trim_matches('"')
        .trim_end_matches('\\')
        .to_lowercase()
}

pub(crate) fn has_entry(list: &[u16], dir: &[u16]) -> bool {
    list.split(|unit| *unit == SEPARATOR)
        .any(|entry| normalized(entry) == normalized(dir))
}

pub(crate) fn with_entry(list: &[u16], dir: &[u16]) -> Result<Option<Vec<u16>>, String> {
    if has_entry(list, dir) {
        return Ok(None);
    }
    if dir.contains(&SEPARATOR) {
        return Err("the folder name holds a semicolon, which separates PATH entries".to_string());
    }
    let closed = list.last() == Some(&SEPARATOR);
    let mut added = list.to_vec();
    if !list.is_empty() && !closed {
        added.push(SEPARATOR);
    }
    added.extend_from_slice(dir);
    if closed {
        added.push(SEPARATOR);
    }
    if added.len() > MAX_UNITS {
        return Err(format!(
            "PATH would be longer than {MAX_UNITS} characters, the most Windows accepts"
        ));
    }
    Ok(Some(added))
}

pub(crate) fn without_entry(list: &[u16], dir: &[u16]) -> Option<Vec<u16>> {
    has_entry(list, dir).then(|| {
        list.split(|unit| *unit == SEPARATOR)
            .filter(|entry| normalized(entry) != normalized(dir))
            .collect::<Vec<_>>()
            .join(&SEPARATOR)
    })
}

#[cfg(test)]
mod tests;
