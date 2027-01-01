use std::collections::BTreeMap;

use super::{Found, ALLOWLIST, HELPERS, HELPER_MODULE, IMAGE_HELPER_MODULE};

const REASON_SEPARATOR: &str = "  # ";
const COUNT_PREFIX: &str = "# entries: ";
const GROWTH_PREFIX: &str = "# growth: #";

pub(super) struct Parsed {
    pub(super) keys: Vec<String>,
    pub(super) declared: Option<usize>,
    pub(super) growth: Vec<String>,
    pub(super) errors: Vec<String>,
}

pub(super) fn key(path: &str, snippet: &str) -> String {
    format!("{path}:{snippet}")
}

pub(super) fn entry_of(line: &str) -> Option<(&str, &str)> {
    if line.starts_with('#') || line.trim().is_empty() {
        return None;
    }
    let (entry, reason) = line.split_once(REASON_SEPARATOR)?;
    (!reason.trim().is_empty() && entry.contains(':')).then_some((entry, reason))
}

pub(super) fn render(found: &Found, reason: &str) -> String {
    format!(
        "{}{REASON_SEPARATOR}{reason}",
        key(&found.path, &found.snippet)
    )
}

pub(super) fn parse(text: &str) -> Parsed {
    let mut parsed = Parsed {
        keys: Vec::new(),
        declared: None,
        growth: Vec::new(),
        errors: Vec::new(),
    };
    for (index, line) in text.lines().enumerate() {
        let number = index + 1;
        if let Some(count) = line.strip_prefix(COUNT_PREFIX) {
            match count.trim().parse() {
                Ok(count) => parsed.declared = Some(count),
                Err(_) => parsed
                    .errors
                    .push(format!("{ALLOWLIST}:{number}: unreadable entry count")),
            }
        } else if let Some(reference) = line.strip_prefix(GROWTH_PREFIX) {
            parsed.growth.push(reference.trim().to_string());
        } else if line.trim().is_empty() || line.starts_with('#') {
        } else if let Some((entry, reason)) = line.split_once(REASON_SEPARATOR) {
            if reason.trim().is_empty() || !entry.contains(':') {
                parsed.errors.push(format!(
                    "{ALLOWLIST}:{number}: entry needs `path:snippet{REASON_SEPARATOR}reason`"
                ));
            } else {
                parsed.keys.push(entry.to_string());
            }
        } else {
            parsed.errors.push(format!(
                "{ALLOWLIST}:{number}: entry has no `{}reason` part",
                REASON_SEPARATOR.trim_end()
            ));
        }
    }
    parsed
}

pub(super) fn check(found: &[Found], allowlist: &str, base: Option<&str>) -> Vec<String> {
    let parsed = parse(allowlist);
    let mut errors = parsed.errors.clone();
    if let Some(declared) = parsed.declared {
        if declared != parsed.keys.len() {
            errors.push(format!(
                "{ALLOWLIST}: header says {declared} entries but the file has {}",
                parsed.keys.len()
            ));
        }
    } else {
        errors.push(format!("{ALLOWLIST}: missing `{COUNT_PREFIX}<n>` header"));
    }

    let mut remaining: BTreeMap<&str, usize> = BTreeMap::new();
    for entry in &parsed.keys {
        *remaining.entry(entry.as_str()).or_default() += 1;
    }
    let mut new_sites = 0;
    for site in found {
        let site_key = key(&site.path, &site.snippet);
        match remaining.get_mut(site_key.as_str()) {
            Some(count) if *count > 0 => *count -= 1,
            _ => {
                new_sites += 1;
                errors.push(format!(
                    "{}:{}: {} sized by something that is not a literal, a const or a charged helper call: {}",
                    site.path,
                    site.line,
                    site.family.name(),
                    site.snippet
                ));
            }
        }
    }
    if new_sites > 0 {
        errors.push(format!(
            "use {} from {HELPER_MODULE} (or {IMAGE_HELPER_MODULE} in iqleb-image), or bound the size by a literal or a const",
            HELPERS.join(" / ")
        ));
    }
    for (entry, count) in remaining {
        for _ in 0..count {
            errors.push(format!(
                "{ALLOWLIST}: entry no longer matches a site, delete it: {entry}"
            ));
        }
    }

    if let Some(base) = base {
        let base = parse(base);
        let added_growth_note = parsed.growth.iter().any(|r| !base.growth.contains(r));
        if parsed.keys.len() > base.keys.len() && !added_growth_note {
            errors.push(format!(
                "{ALLOWLIST}: grew from {} to {} entries without a new `{GROWTH_PREFIX}<issue>` line; the allowlist only shrinks",
                base.keys.len(),
                parsed.keys.len()
            ));
        }
    }
    errors
}
