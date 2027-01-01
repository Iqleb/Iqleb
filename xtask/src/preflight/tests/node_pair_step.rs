use super::*;

fn pair(
    suites: Result<(), String>,
    skip: Option<&str>,
    gui: Result<(), String>,
) -> Vec<(String, bool, bool)> {
    let mut results = Vec::new();
    node_pair::run(
        &mut results,
        |results| run_step(results, "suites", None, || suites),
        ("gui", skip.map(str::to_string)),
        |_| gui,
    );
    results
        .iter()
        .map(|result| {
            (
                result.name.clone(),
                matches!(result.outcome, Outcome::Fail),
                matches!(result.outcome, Outcome::Skip(_)),
            )
        })
        .collect()
}

#[test]
fn each_failure_is_kept_and_the_order_is_fixed() {
    for (suites, gui) in [(false, false), (true, false), (false, true), (true, true)] {
        let outcome = |fails: bool| {
            if fails {
                Err("seeded".to_string())
            } else {
                Ok(())
            }
        };
        assert_eq!(
            pair(outcome(suites), None, outcome(gui)),
            [
                ("suites".to_string(), suites, false),
                ("gui".to_string(), gui, false)
            ]
        );
    }
}

#[test]
fn a_skipped_step_does_not_run_and_the_other_one_does() {
    assert_eq!(
        pair(
            Err("seeded".to_string()),
            Some("no browser"),
            Err("ran".to_string())
        ),
        [
            ("suites".to_string(), true, false),
            ("gui".to_string(), false, true)
        ]
    );
}

#[test]
fn the_second_step_starts_after_the_first_has_finished() {
    let finished = std::cell::Cell::new(false);
    let mut results = Vec::new();
    node_pair::run(
        &mut results,
        |results| {
            run_step(results, "suites", None, || Ok(()));
            finished.set(true);
        },
        ("gui", None),
        |_| {
            if finished.get() {
                Ok(())
            } else {
                Err("started beside the suites".to_string())
            }
        },
    );
    assert_eq!(results.len(), 2);
    assert!(matches!(results[1].outcome, Outcome::Pass));
}

#[test]
fn the_other_step_runs_while_the_first_one_does() {
    let (to_other, from_first) = std::sync::mpsc::channel();
    let (to_first, from_other) = std::sync::mpsc::channel();
    let wait = std::time::Duration::from_secs(10);
    let mut heard_other = false;
    let beside = node_pair::beside(
        || {
            to_other.send(()).unwrap();
            heard_other = from_other.recv_timeout(wait).is_ok();
        },
        Some(move |output: &mut String| {
            to_first.send(()).unwrap();
            output.push_str("own output");
            from_first.recv_timeout(wait).map_err(|e| e.to_string())
        }),
    )
    .unwrap();
    assert!(heard_other);
    assert_eq!(beside.verdict, Ok(()));
    assert_eq!(beside.output, "own output");
}

#[test]
fn the_gui_step_starts_after_the_overlapped_step_has_finished() {
    let finished = std::sync::atomic::AtomicBool::new(false);
    let mut results = Vec::new();
    node_pair::run(
        &mut results,
        |_| {
            node_pair::beside(
                || {},
                Some(|_: &mut String| {
                    std::thread::sleep(std::time::Duration::from_millis(200));
                    finished.store(true, std::sync::atomic::Ordering::SeqCst);
                    Ok(())
                }),
            );
        },
        ("gui", None),
        |_| {
            finished
                .load(std::sync::atomic::Ordering::SeqCst)
                .then_some(())
                .ok_or_else(|| "started beside mockdata".to_string())
        },
    );
    assert!(matches!(results[0].outcome, Outcome::Pass));
}

#[test]
fn a_failure_on_either_side_is_kept() {
    for (first_fails, other_fails) in [(true, false), (false, true), (true, true)] {
        let mut results = Vec::new();
        let beside = node_pair::beside(
            || {
                run_step(&mut results, "suites", None, || {
                    (!first_fails)
                        .then_some(())
                        .ok_or_else(|| "seeded".to_string())
                })
            },
            Some(|_: &mut String| {
                (!other_fails)
                    .then_some(())
                    .ok_or_else(|| "seeded".to_string())
            }),
        )
        .unwrap();
        node_pair::record(&mut results, "mockdata", beside);
        let failed: Vec<_> = results
            .iter()
            .map(|r| (r.name.as_str(), matches!(r.outcome, Outcome::Fail)))
            .collect();
        assert_eq!(failed, [("suites", first_fails), ("mockdata", other_fails)]);
    }
}

#[test]
fn a_panic_in_the_overlapped_step_is_a_failure() {
    let mut first_ran = false;
    let beside = node_pair::beside(
        || first_ran = true,
        Some(|_: &mut String| -> Result<(), String> { panic!("seeded") }),
    )
    .unwrap();
    assert!(first_ran);
    assert!(beside.verdict.is_err());
}

#[test]
fn without_another_step_only_the_first_one_runs() {
    let mut first_ran = false;
    let none = None::<fn(&mut String) -> Result<(), String>>;
    assert!(node_pair::beside(|| first_ran = true, none).is_none());
    assert!(first_ran);
}

#[test]
fn overlap_is_refused_unless_the_run_is_full_and_the_host_is_large_and_free() {
    let cpus = node_pair::OVERLAP_MIN_CPUS;
    let free = Some(node_pair::OVERLAP_MIN_FREE_MIB);
    let refused = |all_steps, cpus, memory, free: Option<u64>| {
        node_pair::overlap_refusal(all_steps, cpus, memory, || free).is_some()
    };
    assert!(!refused(true, cpus, Some(31), free));
    assert!(refused(false, cpus, Some(31), free));
    assert!(refused(true, cpus - 1, Some(31), free));
    assert!(refused(true, cpus, None, free));
    assert!(refused(true, cpus, Some(build_jobs::LOW_MEMORY_GIB), free));
    assert!(refused(true, cpus, Some(31), None));
    assert!(refused(
        true,
        cpus,
        Some(31),
        Some(node_pair::OVERLAP_MIN_FREE_MIB - 1)
    ));
}

#[test]
fn overlap_is_admitted_only_when_asked_for_and_both_steps_would_run() {
    let admits = |setting, skip: &[&str], uv_probe: Result<(), String>| {
        let options = Options {
            all_steps: true,
            skip: skip.iter().map(|step| step.to_string()).collect(),
            ..argument_parsing::defaults()
        };
        node_pair::admits_overlap(
            setting,
            &options,
            explicit_skip(&options, "mockdata").as_deref(),
            &uv_probe,
            node_pair::OVERLAP_MIN_CPUS,
            Some(31),
            || Some(node_pair::OVERLAP_MIN_FREE_MIB),
        )
    };
    assert!(admits(Some("1"), &[], Ok(())));
    for setting in [None, Some(""), Some("0"), Some("true")] {
        assert!(!admits(setting, &[], Ok(())), "{setting:?}");
    }
    assert!(!admits(Some("1"), &["mockdata"], Ok(())));
    assert!(!admits(Some("1"), &["node-script-tests"], Ok(())));
    assert!(!admits(Some("1"), &[], Err("seeded".to_string())));
}
