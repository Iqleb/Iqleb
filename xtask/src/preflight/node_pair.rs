use std::time::Instant;

use super::*;

pub(super) const OVERLAP_ENV: &str = "IQLEB_PREFLIGHT_MOCKDATA_OVERLAP";
pub(super) const OVERLAP_MIN_CPUS: usize = 16;
pub(super) const OVERLAP_MIN_FREE_MIB: u64 = 8 * 1024;

pub(super) struct Beside {
    pub(super) secs: f64,
    pub(super) output: String,
    pub(super) verdict: Result<(), String>,
}

pub(super) fn run(
    results: &mut Vec<StepResult>,
    first: impl FnOnce(&mut Vec<StepResult>),
    then: (&str, Option<String>),
    captured: impl FnOnce(&mut String) -> Result<(), String>,
) {
    let (name, skip) = then;
    first(results);
    let mut output = String::new();
    run_step(results, name, skip, || captured(&mut output));
    print_captured(name, &output);
}

pub(super) fn beside(
    first: impl FnOnce(),
    other: Option<impl FnOnce(&mut String) -> Result<(), String> + Send>,
) -> Option<Beside> {
    let Some(other) = other else {
        first();
        return None;
    };
    std::thread::scope(|scope| {
        let other = scope.spawn(|| {
            let start = Instant::now();
            let mut output = String::new();
            let verdict = other(&mut output);
            Beside {
                secs: start.elapsed().as_secs_f64(),
                output,
                verdict,
            }
        });
        first();
        Some(other.join().unwrap_or_else(|_| Beside {
            secs: 0.0,
            output: String::new(),
            verdict: Err("the step panicked".to_string()),
        }))
    })
}

pub(super) fn record(results: &mut Vec<StepResult>, name: &str, beside: Beside) {
    print_captured(name, &beside.output);
    let (outcome, label, detail) = match beside.verdict {
        Ok(()) => (Outcome::Pass, "pass", Vec::new()),
        Err(error) => {
            eprintln!("{name} failed: {error}");
            (Outcome::Fail, "FAIL", failed_tests::detail_lines(&error))
        }
    };
    println!("{label}  {name}  ({:.1}s)", beside.secs);
    results.push(StepResult {
        elapsed_secs: beside.secs,
        detail,
        ..StepResult::untimed(name, outcome)
    });
}

pub(super) fn admits_overlap(
    setting: Option<&str>,
    options: &Options,
    mockdata_skip: Option<&str>,
    uv_probe: &Result<(), String>,
    cpus: usize,
    memory_gib: Option<u64>,
    free_mib: impl FnOnce() -> Option<u64>,
) -> bool {
    setting == Some("1")
        && mockdata_skip.is_none()
        && uv_probe.is_ok()
        && explicit_skip(options, "node-script-tests").is_none()
        && overlap_refusal(options.all_steps, cpus, memory_gib, free_mib)
            .inspect(|reason| println!("mockdata overlap not used: {reason}"))
            .is_none()
}

pub(super) fn overlap_refusal(
    all_steps: bool,
    cpus: usize,
    memory_gib: Option<u64>,
    free_mib: impl FnOnce() -> Option<u64>,
) -> Option<String> {
    if !all_steps {
        return Some("only an --all-steps run may overlap".to_string());
    }
    if cpus < OVERLAP_MIN_CPUS {
        return Some(format!(
            "{cpus} logical CPUs, fewer than {OVERLAP_MIN_CPUS}"
        ));
    }
    match memory_gib {
        None => return Some("memory size unknown".to_string()),
        Some(gib) if !build_jobs::overlap_lanes(Some(gib)) => {
            return Some(format!("{gib} GiB of memory"));
        }
        Some(_) => {}
    }
    match free_mib() {
        None => Some("free memory unknown".to_string()),
        Some(mib) if mib < OVERLAP_MIN_FREE_MIB => Some(format!(
            "{mib} MiB of free memory, less than {OVERLAP_MIN_FREE_MIB}"
        )),
        Some(_) => None,
    }
}

fn print_captured(name: &str, output: &str) {
    if !output.is_empty() {
        println!("=== {name} output ===");
        print!("{output}");
    }
}
