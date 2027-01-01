use super::*;

const DENY: &str = r#"[graph]
targets = [
    "x86_64-pc-windows-msvc",
    "aarch64-apple-darwin",
]

[bans]
deny = [
    { crate = "thrift", reason = "replaced" },
    { crate = "mio", reason = "network: socket event loop" },
    { crate = "tokio", wrappers = ["tauri"], reason = "iqleb-app: tauri's async command runtime" },
    { crate = "zbus", wrappers = ["tauri-plugin-opener",
        "notify-rust"], reason = "iqleb-app, Linux only: D-Bus" },
    { crate = "h2", reason = "network: HTTP/2" }
]

[sources]
deny = [
    { crate = "socket2", reason = "network: outside bans" },
]
"#;

fn tree(names: &[&str]) -> String {
    names
        .iter()
        .map(|name| format!("{name} v1.0.0\n"))
        .collect()
}

#[test]
fn the_network_list_is_the_network_reasons_and_wrapper_entries_of_bans() {
    let crates = network_crates(DENY).unwrap();
    let names: Vec<&str> = crates.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["mio", "tokio", "zbus", "h2"]);
    assert_eq!(crates[0].desktop_reason, None);
    assert_eq!(
        crates[2].desktop_reason.as_deref(),
        Some("iqleb-app, Linux only: D-Bus")
    );
}

#[test]
fn a_network_crate_in_the_cli_core_or_shell_extension_tree_fails() {
    let crates = network_crates(DENY).unwrap();
    for package in ["iqleb-cli", "iqleb-core", "iqleb-shell-ext"] {
        assert_eq!(
            violations(
                package,
                &names(&tree(&["serde", "tokio", "mio", "tokio"])),
                &crates
            ),
            ["mio", "tokio"]
        );
        assert!(violations(package, &names(&tree(&["serde", "thrift"])), &crates).is_empty());
    }
}

#[test]
fn the_desktop_app_may_link_only_the_wrapper_entries() {
    let crates = network_crates(DENY).unwrap();
    assert!(violations("iqleb", &names(&tree(&["tokio", "zbus (*)"])), &crates).is_empty());
    assert_eq!(
        violations("iqleb", &names(&tree(&["tokio", "mio"])), &crates),
        ["mio"]
    );
}

#[test]
fn the_cli_core_and_shell_extension_allow_lists_are_empty() {
    let crates = network_crates(DENY).unwrap();
    for package in ["iqleb-cli", "iqleb-core", "iqleb-shell-ext"] {
        assert!(allowed(package, &crates).is_empty());
    }
    assert_eq!(allowed("iqleb", &crates).len(), 2);
}

#[test]
fn an_unclosed_bans_entry_is_an_error() {
    let deny = "[bans]\ndeny = [\n    { crate = \"mio\", reason = \"network: x\" } # note\n]\n";
    assert!(network_crates(deny).unwrap_err().contains("not closed"));
}

#[test]
fn the_targets_are_the_graph_targets_of_deny_toml() {
    assert_eq!(
        targets(DENY),
        ["x86_64-pc-windows-msvc", "aarch64-apple-darwin"]
    );
}
