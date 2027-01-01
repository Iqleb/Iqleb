use crate::common::reason_locales::assert_reasons;
use crate::rtf_support::read;

use std::collections::BTreeSet;

use iqleb_core::rich_content::diagnostic_reason_ids;

#[test]
fn every_rtf_reason_id_is_produced_and_translated() {
    let mut seen = BTreeSet::new();
    for name in ["dropped_content", "hyperlinks", "images"] {
        assert_reasons(&read(name).diagnostics, &mut seen);
    }
    let deleted = iqleb_core::rich_content::read_rtf_bytes(br"{\rtf1 a{\deleted b}\par}").unwrap();
    assert_reasons(&deleted.document.diagnostics, &mut seen);
    let symbol =
        iqleb_core::rich_content::read_rtf_bytes(br"{\rtf1{\fonttbl{\f0 Symbol;}}\f0\'f0\par}")
            .unwrap();
    assert_reasons(&symbol.document.diagnostics, &mut seen);
    let rtfd = iqleb_core::rich_content::read_rtfd_entries(
        br"{\rtf1{{\NeXTGraphic missing.png \width100 \height100}}\par}",
        &std::collections::BTreeMap::new(),
    )
    .unwrap();
    assert_reasons(&rtfd.document.diagnostics, &mut seen);
    let expected: BTreeSet<_> = diagnostic_reason_ids()
        .into_iter()
        .filter(|id| id.starts_with("rtf-"))
        .map(str::to_owned)
        .collect();
    assert_eq!(expected.len(), 11);
    assert!(
        expected.is_subset(&seen),
        "{:?}",
        expected.difference(&seen)
    );
}
