use crate::common::read_repo_file as read;

#[test]
fn the_installer_notice_names_the_locked_tauri_cli_and_its_components() {
    let lock = read("pnpm-lock.yaml");
    let cli = lock
        .split("'@tauri-apps/cli':\n")
        .nth(1)
        .and_then(|entry| entry.split("version: ").nth(1))
        .and_then(|rest| rest.lines().next())
        .expect("the Tauri CLI is locked");
    let notices = read("THIRD-PARTY-NOTICES.md");
    let section = notices
        .split("\n## ")
        .find(|section| section.starts_with("Windows installer\n"))
        .expect("the section exists");
    for expected in [
        format!("the Tauri CLI {cli} "),
        "\n- `nsis_tauri_utils` 0.5.3, ".to_string(),
        "Copyright (c) 2019 - 2022 Tauri Programme within The Commons Conservancy".to_string(),
        "Permission is hereby granted, free of charge, to any person obtaining a copy".to_string(),
        "\n- NSIS 3.13, ".to_string(),
        "Copyright (C) 1999-2026 Contributors".to_string(),
        "ZLIB/LIBPNG LICENSE".to_string(),
        "COMMON PUBLIC LICENSE VERSION 1.0".to_string(),
        "SPECIAL EXCEPTION FOR LZMA COMPRESSION MODULE".to_string(),
        "(Copyright 2024 The Chromium Authors)".to_string(),
        "Copyright 2015 The Chromium Authors\n".to_string(),
        "Neither the name of Google LLC nor the names of its".to_string(),
        "Original LZMA SDK Copyright (C) 1999-2006 Igor Pavlov".to_string(),
        "Modifications Copyright (C) 2003-2026 Amir Szekely".to_string(),
        "Copyright (c) 2008 Thomas Gaugler <thomas@dadie.net>\nCopyright (c) 2008-2026 NSIS Contributors\n\nPermission is hereby granted".to_string(),
        "The above copyright notice and this permission notice shall be\nincluded in all copies or substantial portions of the Software.".to_string(),
        "OTHER DEALINGS IN THE SOFTWARE.".to_string(),
    ] {
        assert!(section.contains(&expected), "missing: {expected}");
    }
}
