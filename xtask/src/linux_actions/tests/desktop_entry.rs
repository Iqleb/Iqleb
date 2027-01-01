use super::*;

fn line<'a>(template: &'a str, key: &str) -> &'a str {
    template
        .lines()
        .find_map(|line| line.strip_prefix(key))
        .unwrap_or_else(|| panic!("no {key} line in\n{template}"))
}

#[test]
fn the_desktop_template_is_up_to_date() {
    let checked_in = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join(DESKTOP_TEMPLATE);
    assert_eq!(
        std::fs::read_to_string(&checked_in).unwrap_or_default(),
        desktop_template(),
        "{DESKTOP_TEMPLATE} is stale; rerun `cargo xtask gen-linux-actions`"
    );
}

#[test]
fn the_desktop_entry_opens_files_with_the_app() {
    let template = desktop_template();
    assert_eq!(line(&template, "Exec="), "{{exec}} %F");
    assert_eq!(line(&template, "Categories="), "Utility;");
    assert_eq!(line(&template, "Type="), "Application");
}

#[test]
fn the_desktop_entry_comment_is_in_four_languages() {
    let template = desktop_template();
    for key in ["Comment=", "Comment[ar]=", "Comment[es]=", "Comment[fr]="] {
        assert!(!line(&template, key).is_empty(), "{key} is empty");
    }
}

#[test]
fn the_desktop_mime_types_come_from_the_input_formats_once_each() {
    let template = desktop_template();
    let listed: Vec<&str> = line(&template, "MimeType=")
        .strip_suffix(';')
        .unwrap()
        .split(';')
        .collect();
    let mut expected: Vec<&str> = INPUT_EXTENSIONS
        .iter()
        .copied()
        .filter_map(mime_type)
        .collect();
    expected.dedup();
    let mut unique = listed.clone();
    unique.sort_unstable();
    unique.dedup();
    assert_eq!(unique.len(), listed.len(), "a MIME type is listed twice");
    for mime in ["text/csv", "application/json", "image/png"] {
        assert!(listed.contains(&mime), "{mime} is missing");
    }
    assert!(expected.iter().all(|mime| listed.contains(mime)));
}

#[test]
fn the_desktop_template_uses_only_variables_tauri_fills() {
    let template = desktop_template();
    let mut rest = template.as_str();
    while let Some(start) = rest.find("{{") {
        let end = rest[start..].find("}}").unwrap() + start;
        let name = &rest[start + 2..end];
        assert!(
            ["name", "exec", "icon"].contains(&name),
            "{{{{{name}}}}} is not a variable of the Tauri desktop template"
        );
        rest = &rest[end + 2..];
    }
}
