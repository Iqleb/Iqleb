use iqleb_core::rich_content::{Diagnostic, ReasonParam};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

pub type Entries = BTreeMap<String, BTreeMap<String, String>>;

fn locales_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../src/locales")
}

fn languages() -> Vec<String> {
    std::fs::read_dir(locales_dir())
        .expect("locales dir")
        .map(|entry| entry.unwrap())
        .filter(|entry| entry.file_type().unwrap().is_dir())
        .map(|entry| entry.file_name().into_string().unwrap())
        .collect()
}

pub fn locale_entries() -> Entries {
    let mut entries = Entries::new();
    for lang in languages() {
        let mut texts = BTreeMap::new();
        for file in
            std::fs::read_dir(locales_dir().join(&lang).join("reasons")).expect("reasons dir")
        {
            let json = std::fs::read(file.unwrap().path()).unwrap();
            for (key, text) in serde_json::from_slice::<BTreeMap<String, String>>(&json).unwrap() {
                assert!(
                    texts.insert(key.clone(), text).is_none(),
                    "duplicate {lang} {key}"
                );
            }
        }
        entries.insert(lang, texts);
    }
    entries
}

pub fn key_for(id: &str) -> String {
    let mut key = String::from("reason");
    for part in id.split('-') {
        let mut chars = part.chars();
        key.extend(chars.next().map(|c| c.to_ascii_uppercase()));
        key.push_str(chars.as_str());
    }
    key
}

fn placeholders(template: &str) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    let mut rest = template;
    while let Some(start) = rest.find('{') {
        let Some(end) = rest[start..].find('}') else {
            break;
        };
        found.insert(rest[start + 1..start + end].to_owned());
        rest = &rest[start + end + 1..];
    }
    found
}

pub fn render_english(template: &str, params: &BTreeMap<String, ReasonParam>) -> String {
    let forms: Vec<_> = template
        .split('|')
        .map(|form| form.split_once(' '))
        .collect();
    let plural = template.contains('|')
        && forms
            .iter()
            .all(|form| matches!(form, Some(("one" | "other", _))));
    let mut text = template.to_owned();
    if plural {
        let count = match params.get("count") {
            Some(ReasonParam::Number(count)) => *count,
            _ => panic!("plural template without a numeric count: {template}"),
        };
        let wanted = if count == 1 { "one" } else { "other" };
        text = forms
            .iter()
            .flatten()
            .find(|(category, _)| *category == wanted)
            .unwrap()
            .1
            .to_owned();
    }
    for (name, value) in params {
        let value = match value {
            ReasonParam::Number(number) => number.to_string(),
            ReasonParam::Text(text) => text.clone(),
        };
        text = text.replace(&format!("{{{name}}}"), &value);
    }
    text
}

pub fn assert_reasons(diagnostics: &[Diagnostic], seen: &mut BTreeSet<String>) {
    let entries = locale_entries();
    let known: BTreeSet<_> = iqleb_core::rich_content::diagnostic_reason_ids()
        .into_iter()
        .collect();
    for diagnostic in diagnostics {
        let reason = diagnostic.reason.as_ref().unwrap_or_else(|| {
            panic!(
                "no reason on {}: {}",
                diagnostic.construct, diagnostic.message
            )
        });
        assert!(
            known.contains(reason.id.as_str()),
            "unknown id {}",
            reason.id
        );
        seen.insert(reason.id.clone());
        let key = key_for(&reason.id);
        for (lang, texts) in &entries {
            let template = texts
                .get(&key)
                .unwrap_or_else(|| panic!("{lang} lacks {key}"));
            for name in placeholders(template) {
                assert!(
                    reason.params.contains_key(&name),
                    "{lang} {key} uses {{{name}}} the producer does not pass"
                );
            }
        }
        let english = render_english(&entries["en"][&key], &reason.params);
        assert_eq!(
            english,
            format!("{}: {}", diagnostic.construct, diagnostic.message),
            "{key}"
        );
    }
}
