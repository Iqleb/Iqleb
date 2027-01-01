use std::path::Path;
use std::process::Command;

use iqleb_core::{ConvertReport, IqlebError};

const CHILD_ENV: &str = "IQLEB_PLAIN_TEXT_CHILD";
const NAME: &str = "plain_text_memory::a_text_over_the_memory_budget_is_refused";

fn to_markdown(dir: &Path, name: &str, text: &str) -> Result<ConvertReport, IqlebError> {
    let input = dir.join(name);
    std::fs::write(&input, text).unwrap();
    crate::common::to_markdown(&input, &input.with_extension("md"))
}

fn refusal(dir: &Path, name: &str, text: &str) -> String {
    to_markdown(dir, name, text).unwrap_err().to_string()
}

fn check(dir: &Path) {
    to_markdown(dir, "small.txt", "one\n\ntwo\n").unwrap();
    let text = "a\n\n".repeat(500_000);
    let error = refusal(dir, "large.txt", &text);
    assert!(error.contains("plain text paragraphs"), "{error}");
    let message = |body: &str| format!("Subject: s\nContent-Type: text/plain\n\n{body}\n");
    let error = refusal(dir, "mail.eml", &message(&text));
    assert!(error.contains("memory bytes"), "{error}");
    let part = message(&"a\n\n".repeat(60_000));
    let entry = format!("From a@example.com Thu Jan  1 00:00:00 2026\n{part}\n");
    to_markdown(dir, "one.mbox", &entry).unwrap();
    let error = refusal(dir, "many.mbox", &entry.repeat(8));
    assert!(error.contains("memory bytes"), "{error}");
}

#[test]
fn a_text_over_the_memory_budget_is_refused() {
    if let Some(dir) = std::env::var_os(CHILD_ENV) {
        check(Path::new(&dir));
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let output = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", NAME, "--nocapture"])
        .env(CHILD_ENV, dir.path())
        .env("IQLEB_MEMORY_BUDGET_MB", "128")
        .output()
        .unwrap();
    assert!(
        crate::common::passed_one_test(&output),
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}
