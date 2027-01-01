use crate::common::read_repo_file as read;

fn locked_version(lock: &str, name: &str) -> String {
    let entry = format!("name = \"{name}\"\nversion = \"");
    let start = lock.find(&entry).expect("the package is locked") + entry.len();
    lock[start..].split('"').next().unwrap().to_string()
}

fn section<'a>(text: &'a str, heading: &str) -> &'a str {
    let start = text.find(heading).expect("the section exists") + heading.len();
    text[start..].split("\n## ").next().unwrap()
}

#[test]
fn the_webview2_loader_notice_carries_the_sdk_licence_of_the_locked_package() {
    let notices = read("THIRD-PARTY-NOTICES.md");
    let webview2 = section(&notices, "Microsoft WebView2 SDK\n");
    let bindings = locked_version(&read("Cargo.lock"), "webview2-com-sys");
    for expected in [
        format!("`webview2-com-sys` {bindings}"),
        "`Microsoft.Web.WebView2` 1.0.3800.47".to_string(),
        "Copyright (C) Microsoft Corporation. All rights reserved.".to_string(),
        "Redistribution and use in source and binary forms".to_string(),
        "Redistributions in binary form must reproduce the above".to_string(),
        "THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS".to_string(),
    ] {
        assert!(webview2.contains(&expected), "missing: {expected}");
    }
}
