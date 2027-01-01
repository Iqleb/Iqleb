use super::diff_skip::diff_skip_reason;
use super::exec::run_step;
use super::steps::heavy_test_pass_args;
use super::StepResult;
use std::collections::BTreeSet;

fn line_after<'a>(proof: &'a str, prefix: &str) -> Option<&'a str> {
    proof.lines().find_map(|line| line.strip_prefix(prefix))
}

fn named_files(proof: &str) -> BTreeSet<&str> {
    ["- old files (", "- new files ("]
        .into_iter()
        .filter_map(|prefix| line_after(proof, prefix))
        .flat_map(|line| line.split('`').skip(1).step_by(2))
        .filter(|file| file.ends_with(".rs"))
        .collect()
}

pub(super) fn skip_reason(
    proof: &str,
    resolve: impl Fn(&str) -> Result<Option<String>, String>,
    merge_base: &str,
    head: &str,
    clean: bool,
    changed: &[String],
) -> Result<String, String> {
    proof
        .lines()
        .rev()
        .find(|line| !line.trim().is_empty())
        .filter(|line| line.starts_with("MOVE PROOF: IDENTICAL"))
        .ok_or("the proof does not end with MOVE PROOF: IDENTICAL")?;
    if !proof
        .lines()
        .any(|line| line.starts_with("TEST LISTS: LISTS-IDENTICAL"))
    {
        return Err("the proof has no TEST LISTS: LISTS-IDENTICAL line; run move-proof with --list-old and --list-new".to_string());
    }
    let (base_ref, head_ref) = line_after(proof, "- base `")
        .and_then(|refs| refs.strip_suffix('`')?.split_once("`, head `"))
        .ok_or("the proof names no base and head")?;
    if resolve(base_ref)?.as_deref() != Some(merge_base) {
        return Err(format!("the proof base {base_ref} is not the merge base"));
    }
    if resolve(head_ref)?.as_deref() != Some(head) {
        return Err(format!("the proof head {head_ref} is not HEAD"));
    }
    if !clean {
        return Err("the work tree is not clean".to_string());
    }
    let named = named_files(proof);
    match changed.iter().find(|path| {
        !named.contains(path.as_str())
            && diff_skip_reason("test-workspace", &Ok(vec![path.to_string()])).is_none()
    }) {
        Some(path) => Err(format!("{path} changed but the proof does not name it")),
        None => Ok(format!(
            "moved-only [proof {}]",
            &head[..head.len().min(12)]
        )),
    }
}

pub(super) fn run_compile(
    results: &mut Vec<StepResult>,
    reason: &str,
    compile: impl FnOnce(&[&str]) -> Result<(), String>,
) {
    run_step(results, format!("test: {reason}"), None, || {
        compile(&heavy_test_pass_args(&[]))
    });
}
