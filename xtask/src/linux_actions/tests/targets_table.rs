use super::*;
use std::collections::BTreeMap;

fn page() -> String {
    std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join(TARGETS_PAGE),
    )
    .unwrap()
}

fn rows(page: &str) -> BTreeMap<String, (String, String)> {
    page.lines()
        .filter(|line| line.starts_with("| `."))
        .flat_map(|line| {
            let cells: Vec<&str> = line.trim_matches('|').split('|').map(str::trim).collect();
            let [extensions, thunar, dolphin] = cells[..] else {
                panic!("not three cells: {line}");
            };
            extensions
                .split(", ")
                .map(|ext| {
                    (
                        ext.trim_matches('`').trim_start_matches('.').to_string(),
                        (thunar.to_string(), dolphin.to_string()),
                    )
                })
                .collect::<Vec<_>>()
        })
        .collect()
}

fn thunar_menu(ext: &str) -> String {
    let words: Vec<String> = xfce_fragment()
        .split("<action>\n")
        .skip(1)
        .filter(|action| thunar_patterns(action).contains(&format!("*.{ext}")))
        .map(|action| {
            let (_, name) = action.split_once("▸ to ").unwrap();
            name.split_once("</name>").unwrap().0.to_string()
        })
        .collect();
    words.join(", ")
}

fn dolphin_menu(mime: &str) -> String {
    let words: Vec<String> = offered_targets()
        .into_iter()
        .flat_map(kde_service_menus)
        .filter(|(_, desktop)| service_menu_mimetypes_of(desktop).iter().any(|m| m == mime))
        .map(|(_, desktop)| {
            desktop
                .lines()
                .find_map(|line| line.strip_prefix("Name=to "))
                .unwrap()
                .to_string()
        })
        .collect();
    words.join(", ")
}

#[test]
fn the_targets_table_is_up_to_date() {
    let page = page();
    assert_eq!(
        page,
        with_targets_table(&page).unwrap(),
        "the table in {TARGETS_PAGE} is stale; rerun `cargo xtask gen-linux-actions`"
    );
}

#[test]
fn the_targets_table_has_one_row_for_each_extension_with_a_menu() {
    let page = page();
    let listed: Vec<&str> = page
        .lines()
        .filter(|line| line.starts_with("| `."))
        .flat_map(|line| line.split('|').nth(1).unwrap().trim().split(", "))
        .collect();
    let rows = rows(&page);
    assert_eq!(listed.len(), rows.len(), "an extension is listed twice");
    for ext in INPUT_EXTENSIONS {
        assert_eq!(
            rows.contains_key(*ext),
            !thunar_menu(ext).is_empty(),
            ".{ext}"
        );
    }
}

#[test]
fn the_targets_table_matches_the_thunar_patterns_and_the_dolphin_mime_types() {
    let rows = rows(&page());
    for (ext, (thunar, dolphin)) in &rows {
        assert_eq!(thunar, &thunar_menu(ext), ".{ext}");
        if dolphin == "**none** — `mime_type` lists no MIME type for it" {
            assert_eq!(mime_type(ext), None, ".{ext}");
            continue;
        }
        let (offer, mime) = dolphin.split_once(" via ").unwrap();
        let offered = match offer {
            "The same" => thunar,
            other => {
                let twin = other
                    .strip_prefix("The `.")
                    .and_then(|rest| rest.strip_suffix("` targets"))
                    .unwrap();
                &rows[twin].0
            }
        };
        assert_eq!(offered, &dolphin_menu(mime.trim_matches('`')), ".{ext}");
    }
}

#[test]
fn a_page_without_the_table_is_refused() {
    assert!(with_targets_table("# Registered extensions\n").is_err());
}

#[test]
fn text_around_the_targets_table_is_kept() {
    for after in ["\nafter\n\nlast\n", "after\n\nlast\n"] {
        for stale in ["", "| stale | row | here |\n"] {
            let page = format!("before\n\n{TARGETS_TABLE_HEADER}{stale}{after}");
            assert_eq!(
                with_targets_table(&page).unwrap(),
                format!(
                    "before\n\n{TARGETS_TABLE_HEADER}{}{after}",
                    targets_table_rows()
                )
            );
        }
    }
}
