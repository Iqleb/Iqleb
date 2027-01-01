use crate::common::reason_locales::{key_for, locale_entries};
use iqleb_core::rich_content::diagnostic_reason_ids;
use std::collections::BTreeSet;

#[test]
fn every_reason_id_is_unique_lower_kebab_and_translated_in_every_locale() {
    let entries = locale_entries();
    let ids = diagnostic_reason_ids();
    let unique: BTreeSet<_> = ids.iter().collect();
    assert_eq!(unique.len(), ids.len(), "duplicate reason id");
    for id in &ids {
        assert!(
            id.split('-').all(|part| !part.is_empty()
                && part
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())),
            "{id} is not lower-kebab"
        );
        for (lang, texts) in &entries {
            assert!(
                texts.contains_key(&key_for(id)),
                "{lang} has no translation for {id}"
            );
        }
    }
}

#[test]
fn locale_tables_carry_no_reason_without_an_id() {
    let entries = locale_entries();
    let keys: BTreeSet<_> = diagnostic_reason_ids()
        .iter()
        .map(|id| key_for(id))
        .collect();
    for (lang, texts) in &entries {
        for key in texts.keys() {
            assert!(keys.contains(key), "{lang} {key} has no matching reason id");
        }
    }
}
