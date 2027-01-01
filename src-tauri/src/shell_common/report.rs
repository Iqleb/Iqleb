use std::path::{Path, PathBuf};

use iqleb_core::rich_content::Diagnostic;

use crate::shell_strings as strings;

const MAX_LISTED_FAILURES: usize = 5;

const MAX_TOAST_NAME_CHARS: usize = 48;

const MAX_TOAST_CAUSE_CHARS: usize = 140;

pub(crate) struct Converted {
    pub(crate) output: PathBuf,
    pub(crate) notes: Vec<String>,
    pub(crate) warnings: Vec<Diagnostic>,
}

impl Converted {
    fn has_notes(&self) -> bool {
        !self.notes.is_empty() || !self.warnings.is_empty()
    }
}

pub(crate) struct FileOutcome {
    pub(crate) input: PathBuf,
    pub(crate) result: Result<Converted, String>,
}

pub(crate) struct BatchSummary {
    pub(crate) title: String,
    pub(crate) body: String,
    pub(crate) all_ok: bool,
}

pub(crate) fn file_name_or_path(path: &Path) -> String {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string());
    match name.rfind('\\') {
        Some(i) if i + 1 < name.len() => name[i + 1..].to_string(),
        _ => name,
    }
}

fn toast_file_name(path: &Path) -> String {
    truncate_middle(&file_name_or_path(path), MAX_TOAST_NAME_CHARS)
}

fn truncate_middle(name: &str, max: usize) -> String {
    let count = name.chars().count();
    if count <= max {
        return name.to_string();
    }
    let head = (max - 1) / 2;
    let tail = max - 1 - head;
    let mut out: String = name.chars().take(head).collect();
    out.push('…');
    out.extend(name.chars().skip(count - tail));
    out
}

fn is_absolute_text(text: &str) -> bool {
    match text.as_bytes() {
        [b'/' | b'\\', ..] => true,
        [drive, b':', b'/' | b'\\', ..] => drive.is_ascii_alphabetic(),
        _ => false,
    }
}

fn name_quoted_paths(message: &str) -> String {
    let mut out = String::new();
    let mut rest = message;
    while let Some(start) = rest.find('\'') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        let end = after.char_indices().find_map(|(at, c)| {
            let next = after[at + c.len_utf8()..].chars().next();
            (c == '\'' && next.is_none_or(|n| matches!(n, ':' | ' ' | ')' | '.' | ',')))
                .then_some(at)
        });
        match end.map(|end| (end, Path::new(&after[..end]))) {
            Some((end, path)) if is_absolute_text(&after[..end]) => {
                out.push_str(&toast_file_name(path));
                rest = &after[end + 1..];
            }
            _ => {
                out.push('\'');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

fn toast_failure(input: &Path, message: &str) -> String {
    let path = input.display().to_string();
    let message = message
        .replace(&format!("'{path}'"), &toast_file_name(input))
        .replace(&path, &toast_file_name(input));
    let message = name_quoted_paths(&message);
    let message = message.lines().next().unwrap_or_default();
    let end = message.find(": ").map_or(message.len(), |colon| {
        message[colon..]
            .find(" — ")
            .map_or(message.len(), |marker| colon + marker)
    });
    let cause = &message[..end];
    if cause.chars().count() <= MAX_TOAST_CAUSE_CHARS {
        return cause.to_string();
    }
    let mut capped: String = cause.chars().take(MAX_TOAST_CAUSE_CHARS - 1).collect();
    capped.push('…');
    capped
}

fn with_notes(body: String, converted: &Converted) -> String {
    match (converted.notes.as_slice(), converted.warnings.as_slice()) {
        ([], []) => body,
        ([note], []) => strings::with_note(&body, note),
        ([], [warning]) => strings::with_note(&body, &warning.message),
        (notes, warnings) => strings::with_note_count(&body, notes.len() + warnings.len()),
    }
}

fn with_noted_files(text: String, noted: usize) -> String {
    if noted == 0 {
        text
    } else {
        strings::with_noted_files(&text, noted)
    }
}

pub(crate) fn summarize(outcomes: &[FileOutcome]) -> BatchSummary {
    if let [only] = outcomes {
        return match &only.result {
            Ok(converted) => BatchSummary {
                title: strings::APP_NAME.to_string(),
                body: with_notes(
                    strings::converted_to(&toast_file_name(&converted.output)),
                    converted,
                ),
                all_ok: true,
            },
            Err(message) => BatchSummary {
                title: strings::FAILURE_TITLE.to_string(),
                body: toast_failure(&only.input, message),
                all_ok: false,
            },
        };
    }

    let total = outcomes.len();
    let noted = outcomes
        .iter()
        .filter(|o| o.result.as_ref().is_ok_and(Converted::has_notes))
        .count();
    let failures: Vec<&FileOutcome> = outcomes.iter().filter(|o| o.result.is_err()).collect();
    if failures.is_empty() {
        return BatchSummary {
            title: strings::APP_NAME.to_string(),
            body: with_noted_files(strings::converted_count(total), noted),
            all_ok: true,
        };
    }

    let mut failed_names: Vec<String> = failures
        .iter()
        .take(MAX_LISTED_FAILURES)
        .map(|o| toast_file_name(&o.input))
        .collect();
    if failures.len() > MAX_LISTED_FAILURES {
        failed_names.push(strings::and_more(failures.len() - MAX_LISTED_FAILURES));
    }
    let detail = strings::failed_list(&failed_names);

    let succeeded = total - failures.len();
    if succeeded == 0 {
        BatchSummary {
            title: strings::FAILURE_TITLE.to_string(),
            body: strings::all_failed(total, &detail),
            all_ok: false,
        }
    } else {
        BatchSummary {
            title: with_noted_files(strings::partial_title(succeeded, total), noted),
            body: detail,
            all_ok: false,
        }
    }
}

pub(crate) fn console_report(
    outcomes: &[FileOutcome],
    summary: &BatchSummary,
    out: &mut impl std::io::Write,
    err: &mut impl std::io::Write,
) {
    let batch = outcomes.len() > 1;
    for outcome in outcomes {
        let input = outcome.input.display().to_string();
        match &outcome.result {
            Ok(converted) => {
                let output = converted.output.display().to_string();
                let _ = writeln!(out, "{}", strings::console_ok_line(&input, &output));
                let prefix = if batch {
                    strings::console_prefix(&input)
                } else {
                    String::new()
                };
                for note in &converted.notes {
                    let _ = writeln!(err, "{}", strings::console_note_line(&prefix, note));
                }
                for warning in &converted.warnings {
                    let _ = writeln!(err, "{}", strings::console_warning_line(&prefix, warning));
                }
            }
            Err(message) => {
                let _ = writeln!(err, "{}", strings::console_failed_line(&input, message));
            }
        }
    }
    let line = strings::console_summary_line(&summary.title, &summary.body);
    let _ = if summary.all_ok {
        writeln!(out, "{line}")
    } else {
        writeln!(err, "{line}")
    };
}

#[cfg(test)]
mod tests;
