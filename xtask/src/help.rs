use std::io::Write;

use super::*;

pub(super) fn write_help_if_requested(args: &[String], output: &mut impl Write) -> Option<u8> {
    if matches!(
        args.first().map(String::as_str),
        Some("--help" | "-h" | "help")
    ) {
        writeln!(output, "{USAGE}").expect("writing usage to stdout should succeed");
        Some(0)
    } else {
        None
    }
}

pub(super) const SELF_HELPING: &[&str] = &[
    "deny",
    "fuzz-smoke",
    "release-notes",
    "preflight",
    "gen-ipc-contract",
    "gen-test-registry",
    "gen-third-party-notices",
    "run",
    "cli",
    "desktop",
];

pub(super) fn subcommand_usage(name: &str) -> Option<String> {
    let synopsis_prefix = format!("cargo xtask {name}");
    let mut lines = USAGE.lines().peekable();
    let mut sections = Vec::new();
    while let Some(line) = lines.next() {
        let trimmed = line.trim_start_matches("usage: ").trim_start();
        let is_synopsis = line.starts_with("usage: ") || line.starts_with("       cargo xtask ");
        if is_synopsis
            && trimmed
                .strip_prefix(&synopsis_prefix)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with(' '))
        {
            let mut synopsis = vec![format!(
                "usage: {}",
                trimmed.trim_end_matches('\\').trim_end()
            )];
            while let Some(next) = lines.peek().filter(|next| next.starts_with("         ")) {
                synopsis.push(next.trim_end_matches('\\').trim_end().to_string());
                lines.next();
            }
            sections.push(synopsis.join("\n"));
        } else if line == format!("{name} flags:") || line == format!("{name}:") {
            let mut body = vec![line.to_string()];
            while let Some(next) = lines.peek().filter(|next| !next.is_empty()) {
                body.push(next.to_string());
                lines.next();
            }
            sections.push(body.join("\n"));
        }
    }
    (!sections.is_empty()).then(|| sections.join("\n\n"))
}

pub(super) fn write_subcommand_help_if_requested(
    args: &[String],
    output: &mut impl Write,
) -> Option<u8> {
    let name = args.first()?;
    if SELF_HELPING.contains(&name.as_str())
        || !args[1..].iter().any(|a| a == "--help" || a == "-h")
    {
        return None;
    }
    let usage = subcommand_usage(match name.as_str() {
        "all" | "explorer" => "run",
        other => other,
    })?;
    writeln!(output, "{usage}").expect("writing usage to stdout should succeed");
    Some(0)
}

pub(super) fn write_unknown_usage(output: &mut impl Write) -> u8 {
    writeln!(output, "{USAGE}").expect("writing usage to stderr should succeed");
    1
}
