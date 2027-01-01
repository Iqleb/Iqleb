use super::*;

pub(super) fn exit_code(findings: &[Finding]) -> u8 {
    u8::from(findings.iter().any(|f| f.verdict == Verdict::Introduced)) * EXIT_INTRODUCED
}

pub(super) fn exit_code_with_plan(findings: &[Finding], complete: bool) -> u8 {
    match exit_code(findings) {
        0 if !complete => EXIT_ERROR,
        code => code,
    }
}

pub(super) fn finding_lines(steps: &[Step], findings: &[Finding]) -> Vec<String> {
    let mut lines = Vec::new();
    for step in steps {
        let Some(finding) = findings.iter().find(|f| f.step == step.name) else {
            lines.push(format!("ok {}", step.name));
            continue;
        };
        let label = match finding.verdict {
            Verdict::Introduced => "introduced",
            Verdict::Inherited => "inherited",
        };
        if step.retry && !finding.keys.is_empty() {
            for key in &finding.keys {
                lines.push(format!(
                    "{label}: {}",
                    key.strip_prefix("test ").unwrap_or(key)
                ));
            }
        } else {
            lines.push(format!("{label} {}", step.name));
            lines.extend(finding.keys.iter().map(|key| format!("  {key}")));
        }
        lines.extend(finding.tail.iter().map(|line| format!("  {line}")));
        lines.extend(
            finding
                .log
                .iter()
                .map(|log| format!("  log: {}", log.display())),
        );
    }
    lines
}

pub(super) fn print_findings(steps: &[Step], findings: &[Finding]) {
    for line in finding_lines(steps, findings) {
        println!("{line}");
    }
}

pub(super) fn timing_lines(timings: &[Timing]) -> Vec<String> {
    timings
        .iter()
        .map(|t| {
            let verdict = if t.ok { "PASS" } else { "FAIL" };
            format!("{verdict} {} ({:.1}s)", t.step, t.seconds)
        })
        .collect()
}
