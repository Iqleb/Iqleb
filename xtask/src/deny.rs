use std::process::Command;

const USAGE: &str = "\
usage: cargo xtask deny [<cargo-deny check args>...]

  With no arguments, runs `cargo deny check`, which validates the whole
  workspace against deny.toml: security advisories, license policy,
  banned/duplicate crates, and crate sources.

  Any arguments are forwarded to `cargo deny check`, so you can scope it to a
  single check, e.g. `cargo xtask deny advisories` or `cargo xtask deny bans`.";

const INSTALL: &str = "cargo install --locked cargo-deny@0.20.2";

#[derive(Debug, PartialEq)]
enum Probe {
    Ok,
    Warn(String),
    Err(String),
}

fn pinned_version() -> &'static str {
    INSTALL
        .strip_prefix("cargo install --locked cargo-deny@")
        .expect("INSTALL names no cargo-deny version")
}

fn parse_version(text: &str) -> Option<(u64, u64, u64)> {
    let mut parts = text.split('.');
    let mut next = || parts.next()?.parse().ok();
    let version = (next()?, next()?, next()?);
    parts.next().is_none().then_some(version)
}

fn version_problem(probe: Result<(bool, String), String>, pinned: &str) -> Probe {
    let stdout = match probe {
        Ok((true, stdout)) => stdout,
        _ => {
            return Probe::Err(format!(
                "cargo-deny is not installed. Install it with:\n  {INSTALL}"
            ))
        }
    };
    let installed = stdout.split_whitespace().last().unwrap_or_default();
    match (parse_version(installed), parse_version(pinned)) {
        (Some(have), Some(want)) if have < want => Probe::Err(format!(
            "cargo-deny {installed} is older than the pinned {pinned}. Install it with:\n  {INSTALL}"
        )),
        (Some(have), Some(want)) if have > want => Probe::Warn(format!(
            "cargo-deny {installed} is newer than the pinned {pinned}; continuing. Pinned install:\n  {INSTALL}"
        )),
        (Some(_), Some(_)) => Probe::Ok,
        _ => Probe::Warn(format!(
            "could not read the cargo-deny version from {:?}; the pinned version is {pinned}. Pinned install:\n  {INSTALL}",
            stdout.trim()
        )),
    }
}

pub(crate) fn run(args: &[String]) -> Result<(), String> {
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("{USAGE}\n\n  Requires cargo-deny:  {INSTALL}");
        return Ok(());
    }

    let repo_root = &crate::repo_root()?;

    let probe = Command::new("cargo")
        .current_dir(repo_root)
        .args(["deny", "--version"])
        .output()
        .map(|o| {
            (
                o.status.success(),
                String::from_utf8_lossy(&o.stdout).into_owned(),
            )
        })
        .map_err(|e| e.to_string());
    match version_problem(probe, pinned_version()) {
        Probe::Ok => {}
        Probe::Warn(message) => eprintln!("warning: {message}"),
        Probe::Err(message) => return Err(message),
    }

    let status = Command::new("cargo")
        .current_dir(repo_root)
        .arg("deny")
        .arg("check")
        .args(args)
        .status()
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                "`cargo` was not found on PATH".to_string()
            } else {
                format!("failed to run `cargo deny`: {e}")
            }
        })?;

    if status.success() {
        Ok(())
    } else {
        Err(match status.code() {
            Some(code) => format!("`cargo deny check` failed (exit code {code})"),
            None => "`cargo deny check` was terminated by a signal".to_string(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn read(path: &str) -> String {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join(path);
        std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("reading {}: {e}", path.display()))
    }

    fn section<'a>(config: &'a str, header: &str) -> Vec<&'a str> {
        config
            .lines()
            .skip_while(|line| *line != header)
            .skip(1)
            .take_while(|line| !line.starts_with('['))
            .collect()
    }

    #[test]
    fn deny_toml_fails_transitive_unsound_advisories_and_unmatched_ignores() {
        let config = read("deny.toml");
        let advisories = section(&config, "[advisories]");
        for setting in ["unsound = \"all\"", "unused-ignored-advisory = \"deny\""] {
            assert!(
                advisories.contains(&setting),
                "deny.toml's [advisories] does not set `{setting}`"
            );
        }
    }

    #[test]
    fn deny_toml_fails_license_allowances_no_crate_uses() {
        let config = read("deny.toml");
        let licenses = section(&config, "[licenses]");
        assert!(
            licenses.contains(&"unused-allowed-license = \"deny\""),
            "deny.toml's [licenses] does not set `unused-allowed-license = \"deny\"`"
        );
    }

    #[test]
    fn deny_toml_leaves_advisory_db_fetching_to_the_pinned_cargo_deny() {
        assert!(
            !read("deny.toml")
                .lines()
                .any(|line| line.starts_with("git-fetch-with-cli")),
            "deny.toml sets `git-fetch-with-cli`, which has no effect under the pinned cargo-deny"
        );
    }

    #[test]
    fn ci_the_session_hook_and_contributing_install_one_cargo_deny() {
        let version = pinned_version();
        for (path, pin) in [
            (
                ".github/workflows/ci.yml",
                format!("tool: cargo-deny@{version}"),
            ),
            (
                ".claude/hooks/session-start.sh",
                format!("CARGO_DENY_VERSION=\"{version}\""),
            ),
            ("CONTRIBUTING.md", INSTALL.to_string()),
        ] {
            assert!(read(path).contains(&pin), "{path} does not contain `{pin}`");
        }
    }

    fn probe(version: &str) -> Probe {
        version_problem(Ok((true, format!("cargo-deny {version}\n"))), "0.20.2")
    }

    #[test]
    fn missing_cargo_deny_names_the_install_command() {
        let expected = Probe::Err(format!(
            "cargo-deny is not installed. Install it with:\n  {INSTALL}"
        ));
        assert_eq!(
            version_problem(Ok((false, String::new())), "0.20.2"),
            expected
        );
        assert_eq!(
            version_problem(Err("not found".to_string()), "0.20.2"),
            expected
        );
    }

    #[test]
    fn older_cargo_deny_names_both_versions_and_the_install_command() {
        let Probe::Err(message) = probe("0.18.6") else {
            panic!("older version was not an error");
        };
        assert!(message.contains("0.18.6") && message.contains("0.20.2"));
        assert!(message.contains(INSTALL));
    }

    #[test]
    fn newer_cargo_deny_warns_with_both_versions_and_the_install_command() {
        let Probe::Warn(message) = probe("0.21.0") else {
            panic!("newer version was not a warning");
        };
        assert!(message.contains("0.21.0") && message.contains("0.20.2"));
        assert!(message.contains(INSTALL));
    }

    #[test]
    fn matching_cargo_deny_passes() {
        assert_eq!(probe("0.20.2"), Probe::Ok);
        assert_eq!(probe(pinned_version()), Probe::Ok);
    }

    #[test]
    fn unparseable_cargo_deny_version_warns() {
        let Probe::Warn(message) = version_problem(Ok((true, "garbage\n".to_string())), "0.20.2")
        else {
            panic!("unparseable output was not a warning");
        };
        assert!(message.contains("0.20.2") && message.contains(INSTALL));
    }
}
