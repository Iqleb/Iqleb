use std::path::Path;

fn lines_after(header: &str) -> Vec<String> {
    let text = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../deny.toml"))
        .unwrap();
    text.lines()
        .map(|line| line.trim().to_string())
        .skip_while(|line| line != header)
        .skip(1)
        .collect()
}

fn deny_entries() -> Vec<String> {
    let mut entries = Vec::new();
    let mut open: Option<String> = None;
    for line in lines_after("[bans]") {
        if line.starts_with('[') {
            break;
        }
        if let Some(entry) = open.as_mut() {
            entry.push(' ');
            entry.push_str(&line);
        } else if line.starts_with("{ crate") {
            open = Some(line.clone());
        }
        if open.as_deref().is_some_and(|entry| entry.ends_with("},")) {
            entries.push(open.take().unwrap());
        }
    }
    entries
}

fn quoted_triples(lines: impl Iterator<Item = String>) -> Vec<String> {
    let mut triples: Vec<String> = lines
        .filter_map(|line| {
            line.strip_prefix('"')
                .and_then(|rest| rest.strip_suffix("\","))
                .map(str::to_string)
        })
        .collect();
    triples.sort();
    triples
}

#[test]
fn graph_is_the_targets_the_notices_are_built_for() {
    let notices = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("src/third_party_notices/graph.rs"),
    )
    .unwrap();
    let built_for = quoted_triples(
        notices
            .lines()
            .map(|line| line.trim().to_string())
            .skip_while(|line| !line.starts_with("pub(super) const TARGETS"))
            .skip(1)
            .take_while(|line| line != "];"),
    );
    assert_eq!(built_for.len(), 5);
    let graph = lines_after("[graph]")
        .into_iter()
        .take_while(|line| !line.starts_with('['));
    assert_eq!(quoted_triples(graph), built_for);
}

#[test]
fn network_crates_are_banned_and_tokio_cannot_open_sockets() {
    let entries = deny_entries();
    for name in [
        "reqwest",
        "hyper",
        "rustls",
        "openssl",
        "hickory-resolver",
        "mio",
        "socket2",
        "tokio",
    ] {
        let needle = format!("{{ crate = \"{name}\"");
        assert!(
            entries.iter().any(|entry| entry.starts_with(&needle)),
            "{name}"
        );
    }
    let bans = lines_after("[bans]");
    let tokio = bans
        .iter()
        .position(|line| line == "crate = \"tokio\"")
        .unwrap();
    assert_eq!(bans[tokio + 1], "deny = [\"net\"]");
}

#[test]
fn every_exception_names_the_iqleb_app_binary() {
    let exceptions: Vec<String> = deny_entries()
        .into_iter()
        .filter(|entry| entry.contains("wrappers = ["))
        .collect();
    assert_eq!(exceptions.len(), 8);
    for entry in exceptions {
        assert!(entry.contains("iqleb-app"), "{entry}");
    }
}

#[test]
fn the_policy_table_lists_exactly_the_excepted_crates() {
    let doc = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/engineering/dependency-policy.md"),
    )
    .unwrap();
    let mut documented: Vec<String> = doc
        .lines()
        .skip_while(|line| !line.starts_with("| Crate | Allowed under | Binary"))
        .skip(2)
        .take_while(|line| line.starts_with('|'))
        .map(|row| {
            let cells: Vec<&str> = row.split('|').map(str::trim).collect();
            assert_eq!(cells[3], "`iqleb-app`", "{row}");
            cells[1].trim_matches('`').to_string()
        })
        .collect();
    let mut excepted: Vec<String> = deny_entries()
        .into_iter()
        .filter(|entry| entry.contains("wrappers = ["))
        .map(|entry| entry.split('"').nth(1).unwrap().to_string())
        .collect();
    documented.sort();
    excepted.sort();
    assert_eq!(documented, excepted);
}
