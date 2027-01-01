use super::*;

#[test]
fn splice_puts_the_new_section_below_unreleased_and_above_the_previous_release() {
    let changelog = "# Changelog\n\n\
                     ## [Unreleased]\n\n\
                     Fragments live in `docs/changes/`.\n\n\
                     ## [0.1.0] - 2026-01-01\n\n\
                     ### Added\n\n- First release. (X-1)\n";
    let section = "## [0.2.0] - 2026-07-26\n\n### Fixed\n\n- A thing. (Y-2)\n";
    let updated = splice_into_changelog(changelog, section).unwrap();
    assert_eq!(
        updated,
        "# Changelog\n\n\
         ## [Unreleased]\n\n\
         Fragments live in `docs/changes/`.\n\n\
         ## [0.2.0] - 2026-07-26\n\n\
         ### Fixed\n\n- A thing. (Y-2)\n\n\
         ## [0.1.0] - 2026-01-01\n\n\
         ### Added\n\n- First release. (X-1)\n"
    );
}

#[test]
fn splice_appends_when_unreleased_is_the_only_section() {
    let changelog = "# Changelog\n\n## [Unreleased]\n\nSee `docs/changes/`.\n";
    let updated = splice_into_changelog(
        changelog,
        "## [0.1.0] - 2026-07-26\n\n_No user-facing changes._\n",
    )
    .unwrap();
    assert_eq!(
        updated,
        "# Changelog\n\n## [Unreleased]\n\nSee `docs/changes/`.\n\n\
         ## [0.1.0] - 2026-07-26\n\n_No user-facing changes._\n"
    );
}

#[test]
fn changelog_section_returns_what_splice_inserted_between_or_after_releases() {
    let older = "## [0.1.0] - 2026-01-01\n\n### Added\n\n- First release. (X-1)\n";
    let newer = "## [0.2.0] - 2026-07-26\n\n### Fixed\n\n- A thing. (Y-2)\n";
    let changelog =
        splice_into_changelog(&format!("# Changelog\n\n## [Unreleased]\n\n{older}"), newer)
            .unwrap();
    assert_eq!(changelog_section(&changelog, "0.2.0").unwrap(), newer);
    assert_eq!(changelog_section(&changelog, "0.1.0").unwrap(), older);
}

#[test]
fn changelog_section_needs_the_exact_version_heading() {
    let err = changelog_section(
        "# Changelog\n\n## [Unreleased]\n\n## [0.2.0-rc.1] - 2026-07-26\n",
        "0.2.0",
    )
    .unwrap_err();
    assert!(err.contains("## [0.2.0]"), "{err}");
}

#[test]
fn splice_needs_an_unreleased_heading() {
    let err = splice_into_changelog("# Changelog\n\n## [0.1.0] - 2026-01-01\n", "x\n").unwrap_err();
    assert!(err.contains("Unreleased"), "{err}");
}
