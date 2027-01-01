use crate::common::read_repo_file as read;

#[test]
fn the_rust_standard_library_notice_names_the_pinned_toolchain() {
    let toolchain = read("rust-toolchain.toml");
    let channel = toolchain
        .split("\nchannel = \"")
        .nth(1)
        .and_then(|rest| rest.split('"').next())
        .expect("the toolchain is pinned");
    let notices = read("THIRD-PARTY-NOTICES.md");
    let section = notices
        .split("\n## ")
        .find(|section| section.starts_with("Rust standard library\n"))
        .expect("the section exists");
    let unwrapped = section.split_whitespace().collect::<Vec<_>>().join(" ");
    for expected in [
        format!("standard library of Rust {channel},"),
        "Copyright (c) The Rust Project Developers (see https://thanks.rust-lang.org)".to_string(),
        "Permission is hereby granted, free of charge, to any person obtaining a copy".to_string(),
        "Copyright (c) 2005 David Schultz <das@FreeBSD.ORG>".to_string(),
        "UNICODE LICENSE V3".to_string(),
        "LLVM Exceptions to the Apache 2.0 License".to_string(),
    ] {
        assert!(unwrapped.contains(&expected), "missing: {expected}");
    }
    for vendored in [
        "addr2line",
        "adler2",
        "cfg-if",
        "gimli",
        "hashbrown",
        "libc",
        "memchr",
        "miniz_oxide",
        "object",
        "rustc-demangle",
    ] {
        assert!(
            section.contains(&format!("\n- `{vendored}` ")),
            "missing: {vendored}"
        );
    }
}
