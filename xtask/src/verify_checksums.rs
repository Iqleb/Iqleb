use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::checksums::hash_file;

const USAGE: &str = "\
usage: cargo xtask verify-checksums [--dir <dir>] [--out <path>] --expect <name>...

  --dir     Directory whose files the manifest claims to cover.
            Default: current directory.
  --out     Checksum manifest to read. Default: SHA256SUMS (in --dir).
  --expect  One expected file name per occurrence (repeatable). A `*` matches
            any run of characters, so `*.deb` means \"the one .deb\". The
            manifest must cover exactly the expected set: every entry matches
            exactly one pattern and every pattern matches exactly one entry.

Asserts the SHA256SUMS manifest written by `cargo xtask sha256sums`: every
listed file exists and hashes to what the manifest says, and the manifest
names exactly the expected deliverables. This is what makes a workflow_dispatch
dry run of release.yml catch a wrong or incomplete file set before a tag does.";

#[derive(Debug)]
struct Entry {
    digest: String,
    name: String,
}

pub(crate) fn run(args: &[String]) -> Result<(), String> {
    let mut dir = PathBuf::from(".");
    let mut out = PathBuf::from("SHA256SUMS");
    let mut expect: Vec<String> = Vec::new();

    let mut iter = args.iter();
    while let Some(flag) = iter.next() {
        let mut value = |name: &str| {
            iter.next()
                .cloned()
                .ok_or_else(|| format!("{name} needs a value\n{USAGE}"))
        };
        match flag.as_str() {
            "--dir" => dir = value("--dir")?.into(),
            "--out" => out = value("--out")?.into(),
            "--expect" => expect.push(value("--expect")?),
            other => return Err(format!("unknown flag '{other}'\n{USAGE}")),
        }
    }
    if expect.is_empty() {
        return Err(format!("at least one --expect is required\n{USAGE}"));
    }
    if let Some(empty) = expect.iter().find(|p| p.is_empty()) {
        return Err(format!(
            "--expect patterns must not be empty (got '{}')\n{USAGE}",
            empty
        ));
    }

    let manifest_path = if out.is_absolute() {
        out
    } else {
        dir.join(out)
    };
    let entries = read_manifest(&manifest_path)?;

    for entry in &entries {
        let actual =
            hash_file(&dir.join(&entry.name)).map_err(|e| format!("{}: {e}", entry.name))?;
        if actual != entry.digest {
            return Err(format!(
                "{}: checksum mismatch — manifest says {}, file hashes to {}",
                entry.name, entry.digest, actual
            ));
        }
    }

    let names: Vec<String> = entries.iter().map(|e| e.name.clone()).collect();
    let mut by_name: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for pattern in &expect {
        let matched: Vec<String> = names
            .iter()
            .filter(|name| glob_match(pattern, name))
            .cloned()
            .collect();
        match matched.len() {
            0 => {
                return Err(format!(
                    "no manifest entry matches expected pattern '{pattern}' \
                     (manifest covers: {})",
                    join_or_nothing(&names)
                ));
            }
            1 => by_name
                .entry(matched[0].clone())
                .or_default()
                .push(pattern.clone()),
            _ => {
                return Err(format!(
                    "expected pattern '{pattern}' matches {} manifest entries, \
                     expected exactly one: {}",
                    matched.len(),
                    matched.join(", ")
                ));
            }
        }
    }
    for (name, patterns) in &by_name {
        if patterns.len() > 1 {
            return Err(format!(
                "manifest entry '{name}' matches {} --expect patterns, making \
                 the expected set ambiguous: {}",
                patterns.len(),
                patterns
                    .iter()
                    .map(|p| format!("'{p}'"))
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
    }
    for name in &names {
        if !by_name.contains_key(name) {
            return Err(format!(
                "manifest lists '{name}', which no --expect pattern covers \
                 (expected set: {})",
                join_or_nothing(&expect)
            ));
        }
    }

    println!(
        "OK: {} — {} file(s) verified, manifest covers exactly the expected set: {}",
        manifest_path.display(),
        entries.len(),
        names.join(", ")
    );
    Ok(())
}

fn read_manifest(path: &Path) -> Result<Vec<Entry>, String> {
    let text =
        std::fs::read_to_string(path).map_err(|e| format!("reading {}: {e}", path.display()))?;
    let mut entries = Vec::new();
    for (idx, line) in text.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let (digest, name) =
            parse_line(line).map_err(|e| format!("{}:{}: {e}", path.display(), idx + 1))?;
        entries.push(Entry { digest, name });
    }
    Ok(entries)
}

fn parse_line(line: &str) -> Result<(String, String), String> {
    if line.get(64..66) != Some("  ") {
        return Err(format!(
            "expected '<64 hex><two spaces><name>', got: {line:?}"
        ));
    }
    let digest = &line[..64];
    if !digest.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(format!("digest is not 64 hex chars: '{digest}'"));
    }
    let name = &line[66..];
    if name.is_empty() {
        return Err("no file name after the digest".to_string());
    }
    Ok((digest.to_string(), name.to_string()))
}

fn glob_match(pattern: &str, name: &str) -> bool {
    let parts: Vec<&str> = pattern.split('*').collect();
    let last = parts[parts.len() - 1];
    if !name.starts_with(parts[0]) || !name.ends_with(last) {
        return false;
    }
    if parts.len() == 1 {
        return name == pattern;
    }
    if parts[0].len() + last.len() > name.len() {
        return false;
    }
    let mut rest = &name[parts[0].len()..name.len() - last.len()];
    for part in &parts[1..parts.len() - 1] {
        match rest.find(part) {
            Some(pos) => rest = &rest[pos + part.len()..],
            None => return false,
        }
    }
    true
}

fn join_or_nothing(names: &[String]) -> String {
    if names.is_empty() {
        "(nothing)".to_string()
    } else {
        names.join(", ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::checksums;

    fn verify_with(files: &[(&str, &[u8])], expect: &[&str]) -> Result<(), String> {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().to_str().unwrap().to_string();
        let out = tmp.path().join("SHA256SUMS");
        let out_arg = out.to_str().unwrap().to_string();
        for (name, contents) in files {
            std::fs::write(tmp.path().join(name), contents).unwrap();
        }

        checksums::run(&[
            "--dir".to_string(),
            dir.clone(),
            "--out".to_string(),
            out_arg.clone(),
        ])?;

        let mut args = vec!["--dir".to_string(), dir, "--out".to_string(), out_arg];
        for pattern in expect {
            args.push("--expect".to_string());
            args.push(pattern.to_string());
        }
        run(&args)
    }

    #[test]
    fn passes_when_the_manifest_covers_exactly_the_expected_set() {
        verify_with(
            &[
                ("iqleb-windows-x64.zip", b"zip"),
                ("iqleb-cli-x64.exe", b"cli"),
            ],
            &["iqleb-windows-x64.zip", "iqleb-cli-x64.exe"],
        )
        .unwrap();
    }

    #[test]
    fn rejects_a_manifest_that_lists_an_unexpected_file() {
        let err = verify_with(
            &[
                ("iqleb-windows-x64.zip", b"zip"),
                ("iqleb-cli-x64.exe", b"cli"),
                ("stray.txt", b"extra"),
            ],
            &["iqleb-windows-x64.zip", "iqleb-cli-x64.exe"],
        )
        .unwrap_err();
        assert!(
            err.contains("'stray.txt'") && err.contains("no --expect pattern"),
            "{err}"
        );
    }

    #[test]
    fn rejects_a_missing_expected_file() {
        let err = verify_with(
            &[("iqleb-windows-x64.zip", b"zip")],
            &["iqleb-windows-x64.zip", "iqleb-cli-x64.exe"],
        )
        .unwrap_err();
        assert!(
            err.contains("no manifest entry matches expected pattern 'iqleb-cli-x64.exe'"),
            "{err}"
        );
    }

    #[test]
    fn rejects_a_checksum_that_does_not_verify() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().to_str().unwrap().to_string();
        let out = tmp.path().join("SHA256SUMS");
        let out_arg = out.to_str().unwrap().to_string();
        let victim = tmp.path().join("iqleb-cli-x64.exe");
        std::fs::write(&victim, b"cli").unwrap();

        checksums::run(&[
            "--dir".to_string(),
            dir.clone(),
            "--out".to_string(),
            out_arg.clone(),
        ])
        .unwrap();

        std::fs::write(&victim, b"tampered").unwrap();

        let err = run(&[
            "--dir".to_string(),
            dir,
            "--out".to_string(),
            out_arg,
            "--expect".to_string(),
            "iqleb-cli-x64.exe".to_string(),
        ])
        .unwrap_err();
        assert!(err.contains("checksum mismatch"), "{err}");
    }

    #[test]
    fn glob_patterns_stand_for_the_one_file_of_that_type() {
        verify_with(
            &[
                ("iqleb_0.1.0_amd64.deb", b"deb"),
                ("iqleb_0.1.0_amd64.AppImage", b"appimage"),
                ("iqleb-cli-x64.tar.gz", b"tar"),
            ],
            &["*.deb", "*.AppImage", "iqleb-cli-x64.tar.gz"],
        )
        .unwrap();
    }

    #[test]
    fn a_glob_that_matches_two_entries_is_rejected() {
        let err = verify_with(
            &[
                ("iqleb_0.1.0_amd64.deb", b"deb"),
                ("iqleb_0.1.0_arm64.deb", b"deb2"),
                ("iqleb-cli-x64.tar.gz", b"tar"),
            ],
            &["*.deb", "iqleb-cli-x64.tar.gz"],
        )
        .unwrap_err();
        assert!(
            err.contains("matches 2 manifest entries") && err.contains("*.deb"),
            "{err}"
        );
    }

    #[test]
    fn overlapping_or_duplicate_patterns_are_ambiguous() {
        let err = verify_with(&[("a.bin", b"a")], &["a.*", "*.bin"]).unwrap_err();
        assert!(err.contains("ambiguous"), "{err}");

        let err = verify_with(&[("a.bin", b"a")], &["a.bin", "a.bin"]).unwrap_err();
        assert!(err.contains("ambiguous"), "{err}");
    }

    #[test]
    fn a_malformed_line_names_its_line_number() {
        let tmp = tempfile::tempdir().unwrap();
        let manifest = tmp.path().join("SHA256SUMS");
        std::fs::write(&manifest, "not-a-checksum  a.bin\n").unwrap();

        let err = read_manifest(&manifest).unwrap_err();
        assert!(err.contains(":1:"), "{err}");
        assert!(err.contains("expected"), "{err}");
    }

    #[test]
    fn a_multi_byte_character_near_byte_64_names_its_line_number() {
        let tmp = tempfile::tempdir().unwrap();
        let manifest = tmp.path().join("SHA256SUMS");
        for line in [
            format!("{}é  a.txt", "0".repeat(63)),
            format!("{} é a.txt", "0".repeat(64)),
        ] {
            std::fs::write(&manifest, format!("{line}\n")).unwrap();

            let err = read_manifest(&manifest).unwrap_err();
            assert!(err.contains(":1:"), "{err}");
            assert!(err.contains("expected"), "{err}");
        }
    }

    #[test]
    fn a_missing_manifest_is_a_clear_error() {
        let err = read_manifest(Path::new("does-not-exist/SHA256SUMS")).unwrap_err();
        assert!(err.contains("reading does-not-exist/SHA256SUMS"), "{err}");
    }

    #[test]
    fn run_requires_at_least_one_expect_pattern() {
        let err = run(&[]).unwrap_err();
        assert!(err.contains("at least one --expect"), "{err}");
    }

    #[test]
    fn glob_matches_only_star_wildcards() {
        assert!(glob_match("*.deb", "iqleb_0.1.0_amd64.deb"));
        assert!(glob_match("iqleb-*.exe", "iqleb-cli-x64.exe"));
        assert!(glob_match("iqleb-windows-x64.zip", "iqleb-windows-x64.zip"));
        assert!(!glob_match("*.deb", "iqleb_0.1.0_amd64.AppImage"));
        assert!(!glob_match("iqleb-cli-*.exe", "iqleb-windows-x64.zip"));
        assert!(glob_match("*", "anything"));
        assert!(!glob_match("*deb", "deb2"));
        assert!(!glob_match("*.deb", "iqleb_0.1.0_amd64.deb.bak"));
        assert!(glob_match("a.bin", "a.bin"));
        assert!(!glob_match("a.bin", "ab.bin"));
        assert!(glob_match("a*b*c", "aXbYc"));
        assert!(!glob_match("ab*ab", "ab"));
        assert!(!glob_match("a*a", "a"));
    }
}
