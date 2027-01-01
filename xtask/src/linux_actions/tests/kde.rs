use super::*;

#[test]
fn every_service_menu_lists_its_inputs_mime_types_once() {
    for target in offered_targets() {
        let mimetypes = service_menu_mimetypes(target);
        assert!(!mimetypes.is_empty(), "{target:?} lists no MIME type");
        let unique: std::collections::HashSet<&String> = mimetypes.iter().collect();
        assert_eq!(unique.len(), mimetypes.len(), "{target:?}: {mimetypes:?}");
        if offered_only_on_images(target) {
            assert!(
                mimetypes.iter().all(|m| m.starts_with("image/")),
                "{target:?}: {mimetypes:?}"
            );
        }
    }
}

#[test]
fn kde_mimetype_lists_are_exactly_the_filterable_offering_extensions() {
    for target in offered_targets() {
        let mut listed = service_menu_mimetypes(target);
        listed.sort();
        let mut expected: Vec<String> = extensions_offering(target)
            .into_iter()
            .filter_map(mime_type)
            .map(str::to_string)
            .collect();
        expected.sort();
        assert_eq!(
            listed, expected,
            "{target:?} service menu MimeType= drifted"
        );

        for ext in INPUT_EXTENSIONS {
            let offers = InputFormat::from_extension(ext)
                .map(|i| allowed_outputs(i).contains(&target))
                .unwrap_or(false);
            if let (false, Some(mime)) = (offers, mime_type(ext)) {
                assert!(
                    !listed.iter().any(|m| m == mime),
                    "{target:?} service menu lists {mime} (.{ext}), which cannot convert to it"
                );
            }
        }
    }
}

#[test]
fn no_service_menu_filters_on_the_text_plain_supertype() {
    for target in offered_targets() {
        for (_, desktop) in kde_service_menus(target) {
            assert!(
                !desktop.contains("text/plain"),
                "{target:?} service menu filters on text/plain, which inherits \
                 text/csv and application/json back in"
            );
        }
    }
}

#[test]
fn docx_service_menu_accepts_markdown_without_duplicate_mime_types() {
    let desktops: String = kde_service_menus(OutputFormat::Docx)
        .into_iter()
        .map(|(_, desktop)| desktop)
        .collect();
    assert_eq!(desktops.matches("text/markdown").count(), 1);
}

#[test]
fn desktop_exec_quote_escapes_what_the_spec_requires() {
    assert_eq!(desktop_exec_quote("plain"), r#""plain""#);
    assert_eq!(desktop_exec_quote("a$b"), r#""a\\$b""#);
    assert_eq!(desktop_exec_quote(r#"say "hi""#), r#""say \\"hi\\"""#);
    assert_eq!(desktop_exec_quote("a`b"), r#""a\\`b""#);
    assert_eq!(desktop_exec_quote(r"a\b"), r#""a\\\\b""#);
    assert_eq!(desktop_exec_quote("a; b > c & d?"), r#""a; b > c & d?""#);
}

#[test]
fn kde_service_menus_are_valid_desktop_entries() {
    for target in offered_targets() {
        for (_, d) in kde_service_menus(target) {
            assert!(d.contains("\nType=Application\n"), "{target:?}: wrong Type");
            assert!(
                d.lines().any(|l| l.starts_with("Name=")),
                "{target:?}: [Desktop Entry] is missing the required Name key"
            );
            assert!(
                !d.contains("X-KDE-ServiceTypes"),
                "{target:?}: KF5 service-type registration is gone in KF6"
            );
            assert!(
                !d.contains("Encoding="),
                "{target:?}: Encoding= is deprecated and removed from the spec"
            );
            assert!(d.contains("\nIcon=iqleb-app\n"), "{target:?}: wrong Icon");
        }
    }
}

#[test]
fn kde_exec_has_no_field_code_other_than_the_trailing_file_list() {
    for target in offered_targets() {
        for (_, d) in kde_service_menus(target) {
            let exec = d.lines().find_map(|l| l.strip_prefix("Exec=")).unwrap();
            assert_eq!(exec.matches('%').count(), 1, "{target:?}: {exec}");
            assert!(exec.ends_with(" _ %F"), "{target:?}: {exec}");
        }
    }
}

#[test]
fn every_service_menu_names_an_action_that_dolphin_can_run() {
    let mut seen = std::collections::HashSet::new();
    for target in offered_targets() {
        for (_, d) in kde_service_menus(target) {
            let (entry, group) = d.split_once("\n\n").expect("two groups");
            let action = entry
                .lines()
                .find_map(|line| line.strip_prefix("Actions="))
                .and_then(|list| list.strip_suffix(';'))
                .unwrap_or_else(|| panic!("{target:?}: no Actions key"));
            assert!(
                action
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-'),
                "{target:?}: {action}"
            );
            assert!(seen.insert(action.to_string()), "{action} is used twice");
            assert!(group.starts_with(&format!("[Desktop Action {action}]\nName=to ")));
            assert!(group.contains("\nExec="));
            assert!(!entry.contains("\nExec="));
        }
    }
}
