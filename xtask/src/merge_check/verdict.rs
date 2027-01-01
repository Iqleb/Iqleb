use std::collections::BTreeMap;
use std::path::Path;

use super::*;

const UNNAMED_FAILURE_KEY: &str = "a test run failed beyond its named FAILED lines";

pub(super) fn step_output(step: &Step, dir: &Path, output: &str) -> String {
    if step.name == TEST_HYGIENE_STEP {
        return output
            .lines()
            .filter(|line| !line.is_empty())
            .map(|line| format!("error: {TEST_HYGIENE_STEP}: {line}\n"))
            .collect();
    }
    let spanless = [
        "ipc-contract",
        "frontend-formats",
        "site-data",
        "agent-skills",
    ]
    .contains(&step.name);
    if !spanless || !failure_keys(output).is_empty() {
        return output.to_string();
    }
    let stripped = output.replace(&*dir.to_string_lossy(), "");
    match stripped.lines().find(|line| {
        !line.is_empty() && !line.starts_with(char::is_whitespace) && !line.starts_with(CARGO_EXIT)
    }) {
        Some(line) => format!("error: {}: {line}\n", step.name),
        None => output.to_string(),
    }
}

pub(super) fn classify(merged: &str, base: Option<&str>) -> (Verdict, Vec<String>) {
    let merged_keys = failure_keys(merged);
    let Some(base) = base else {
        return (Verdict::Introduced, merged_keys);
    };
    if merged_keys.is_empty() {
        return (Verdict::Introduced, merged_keys);
    }
    let mut remaining = count_keys(&failure_keys(base));
    let mut new_keys = Vec::new();
    for key in &merged_keys {
        match remaining.get_mut(key) {
            Some(count) if *count > 0 => *count -= 1,
            _ => new_keys.push(key.clone()),
        }
    }
    if new_keys.is_empty() && ran_tests_or_was_killed(merged) && unnamed_failures(merged) {
        (Verdict::Introduced, vec![UNNAMED_FAILURE_KEY.to_string()])
    } else if new_keys.is_empty() {
        (Verdict::Inherited, merged_keys)
    } else {
        (Verdict::Introduced, new_keys)
    }
}

pub(super) fn ran_tests_or_was_killed(output: &str) -> bool {
    output.lines().any(|line| {
        line.starts_with("running ")
            || line.contains("test failed, to rerun pass")
            || line
                .strip_prefix(CARGO_EXIT)
                .is_some_and(|code| code.starts_with("none"))
    })
}

pub(super) fn count_keys(keys: &[String]) -> BTreeMap<String, usize> {
    let mut counts = BTreeMap::new();
    for key in keys {
        *counts.entry(key.clone()).or_insert(0) += 1;
    }
    counts
}

pub(super) fn diff_path(rest: &str) -> &str {
    let rest = rest.split(" at line").next().unwrap_or(rest);
    let rest = rest.trim_end_matches(':');
    match rest.rsplit_once(':') {
        Some((path, line)) if is_number(line) => path,
        _ => rest,
    }
}

pub(super) fn span_path(location: &str) -> &str {
    let mut parts = location.rsplitn(3, ':');
    match (parts.next(), parts.next(), parts.next()) {
        (Some(column), Some(line), Some(path)) if is_number(column) && is_number(line) => path,
        _ => location,
    }
}

pub(super) fn is_number(text: &str) -> bool {
    !text.is_empty() && text.chars().all(|c| c.is_ascii_digit())
}

pub(super) fn code_text(trimmed: &str) -> Option<&str> {
    let (number, code) = trimmed.split_once('|')?;
    is_number(number.trim()).then(|| code.trim())
}

pub(super) fn push_spanless(keys: &mut Vec<String>, message: Option<&str>) {
    let Some(message) = message else {
        return;
    };
    let summary = message.starts_with("warning: `")
        || message.contains("could not compile")
        || message.contains("aborting due to")
        || message.contains("build failed")
        || message.contains("test failed, to rerun")
        || message.ends_with(" failed:");
    if !summary {
        keys.push(message.to_string());
    }
}

#[derive(Clone, Copy)]
pub(super) enum Snippet {
    Code(usize),
    Diff(usize),
}

pub(super) fn failure_keys(output: &str) -> Vec<String> {
    let mut keys = Vec::new();
    let mut pending: Option<&str> = None;
    let mut snippet: Option<Snippet> = None;
    for line in output.lines() {
        let trimmed = line.trim_start();
        if let Some(id) = failed_test_ids(trimmed).first() {
            push_spanless(&mut keys, pending.take());
            keys.push(format!("test {id}"));
            snippet = None;
        } else if let Some(rest) = trimmed.strip_prefix("Diff in ") {
            push_spanless(&mut keys, pending.take());
            keys.push(format!("fmt @ {}", diff_path(rest)));
            snippet = Some(Snippet::Diff(keys.len() - 1));
        } else if let Some(location) = trimmed.strip_prefix("--> ") {
            if let Some(message) = pending.take() {
                keys.push(format!("{message} @ {}", span_path(location)));
                snippet = Some(Snippet::Code(keys.len() - 1));
            }
        } else if line.len() == trimmed.len()
            && (trimmed.starts_with("error") || trimmed.starts_with("warning"))
        {
            push_spanless(&mut keys, pending.replace(trimmed));
            snippet = None;
        } else if let Some(Snippet::Code(index)) = snippet {
            if let Some(code) = code_text(trimmed) {
                keys[index].push_str(&format!(" | {code}"));
                snippet = None;
            }
        } else if let Some(Snippet::Diff(index)) = snippet {
            if line.starts_with(['-', '+']) {
                keys[index].push_str(&format!(" | {}", line.trim_end()));
                snippet = None;
            }
        }
    }
    push_spanless(&mut keys, pending);
    keys
}
