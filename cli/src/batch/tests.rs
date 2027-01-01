use super::collisions::directory_merges_case;
use super::*;
use crate::existing::IfExists;

fn job(output: impl Into<PathBuf>) -> Result<BatchJob, PlanError> {
    Ok(BatchJob {
        input: PathBuf::from("in.csv"),
        output: output.into(),
        options: ConvertOptions::default(),
        format: InputFormat::Csv,
        skip_empty_sheet: false,
        fanout: false,
        mirror_root: None,
    })
}

fn case_variant_plan() -> Vec<(PathBuf, Result<BatchJob, PlanError>)> {
    vec![
        (PathBuf::from("data.csv"), job("data.parquet")),
        (PathBuf::from("DATA.json"), job("DATA.parquet")),
    ]
}

#[test]
fn execute_batch_rejects_two_planned_jobs_writing_the_same_output() {
    let planned = vec![
        (PathBuf::from("a.csv"), job("out.parquet")),
        (PathBuf::from("b.csv"), job("out.parquet")),
    ];
    let error = execute_batch(
        planned,
        Some(1),
        false,
        IfExists::Refuse,
        false,
        "files",
        |n, _| format!("{n} files converted"),
    )
    .expect_err("colliding outputs must be rejected before any work starts");
    assert!(error.contains("would both write"));
    assert!(error.contains("out.parquet"));
}

#[test]
fn execute_batch_checks_output_collisions_despite_unrelated_planning_failures() {
    let planned = vec![
        (
            PathBuf::from("bad.csv"),
            Err("could not read bad.csv".to_string().into()),
        ),
        (PathBuf::from("a.csv"), job("out.parquet")),
        (PathBuf::from("b.csv"), job("out.parquet")),
    ];
    let error = execute_batch(
        planned,
        Some(1),
        false,
        IfExists::Refuse,
        false,
        "files",
        |n, _| format!("{n} files converted"),
    )
    .expect_err("the Ok entries still collide even with a failed plan mixed in");
    assert!(error.contains("would both write"));
}

#[test]
fn selected_sources_are_protected_regardless_of_plan_or_order() {
    for failed in [false, true] {
        for reverse in [false, true] {
            let victim = PathBuf::from("data.parquet");
            let victim_plan = if failed {
                Err("same-format conversion".to_string().into())
            } else {
                job("other.csv")
            };
            let mut planned = vec![
                (PathBuf::from("data.csv"), job(&victim)),
                (victim, victim_plan),
            ];
            if reverse {
                planned.reverse();
            }
            let error = check_output_collisions(&planned, |_| {
                panic!("exact source matches do not need a case probe")
            })
            .expect_err("all selected inputs must be protected");
            assert!(error.contains("would overwrite selected input"), "{error}");
            assert!(error.contains("data.csv"), "{error}");
            assert!(error.contains("data.parquet"), "{error}");
        }
    }
}

#[test]
fn selected_source_self_target_is_refused_before_workers() {
    let planned = vec![
        (PathBuf::from("data.csv"), job("sibling.parquet")),
        (PathBuf::from("data.parquet"), job("data.parquet")),
    ];
    let error = check_output_collisions(&planned, |_| {
        panic!("exact self matches do not need a case probe")
    })
    .expect_err("a selected input must not be its own batch destination");
    assert_eq!(
        error,
        "'data.parquet' would write 'data.parquet' and would overwrite selected input 'data.parquet'. Choose a different output directory."
    );
}

#[test]
fn selected_source_case_variants_follow_directory_semantics() {
    for merges in [false, true] {
        let planned = vec![
            (PathBuf::from("data.csv"), job("data.parquet")),
            (
                PathBuf::from("DATA.parquet"),
                Err("bad plan".to_string().into()),
            ),
        ];
        let result = check_output_collisions(&planned, |_| merges);
        if merges {
            let error = result.expect_err("case aliases must be protected");
            assert!(error.contains("would overwrite selected input"), "{error}");
            assert!(error.contains("DATA.parquet"), "{error}");
        } else {
            result.expect("distinct inputs do not block destinations");
        }
    }
}

#[test]
fn selected_sources_use_canonical_parent_identity() {
    let dir = tempfile::tempdir().unwrap();
    let nested = dir.path().join("sub");
    std::fs::create_dir(&nested).unwrap();
    let planned = vec![
        (
            PathBuf::from("data.csv"),
            job(dir.path().join("data.parquet")),
        ),
        (
            nested.join("..").join("data.parquet"),
            Err("bad plan".to_string().into()),
        ),
    ];
    let error = check_output_collisions(&planned, |_| false)
        .expect_err("parent aliases must not hide selected inputs");
    assert!(error.contains("would overwrite selected input"), "{error}");
}

#[test]
fn unicode_case_variant_outputs_collide_on_case_insensitive_filesystems() {
    let planned = vec![
        (PathBuf::from("upper.csv"), job("Ä.parquet")),
        (PathBuf::from("lower.csv"), job("ä.parquet")),
    ];
    let error = check_output_collisions(&planned, |_| true)
        .expect_err("Unicode case variants must not share a destination");
    assert!(error.contains("would both write"), "{error}");
}

#[test]
fn failed_selected_unicode_case_variant_is_protected() {
    let planned = vec![
        (PathBuf::from("data.csv"), job("ä.parquet")),
        (
            PathBuf::from("Ä.parquet"),
            Err("unsupported input".to_string().into()),
        ),
    ];
    let error = check_output_collisions(&planned, |_| true)
        .expect_err("case-equivalent failed inputs must remain protected");
    assert!(error.contains("would overwrite selected input"), "{error}");
}

#[cfg(windows)]
fn short_path(path: &Path) -> Option<PathBuf> {
    let command = format!(r#"for %I in ("{}") do @echo %~sI"#, path.display());
    let output = std::process::Command::new("cmd")
        .args(["/C", &format!("\"{command}\"")])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let path = String::from_utf8(output.stdout).ok()?;
    path.lines().last().map(PathBuf::from)
}

#[cfg(windows)]
#[test]
fn selected_short_path_alias_is_protected() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("data long.parquet");
    std::fs::write(&source, b"selected source").unwrap();
    let Some(alias) = short_path(&source) else {
        return;
    };
    if alias == source {
        return;
    }
    let planned = vec![
        (dir.path().join("data.csv"), job(&source)),
        (alias, Err("unsupported input".to_string().into())),
    ];
    let error = check_output_collisions(&planned, |_| {
        panic!("canonical aliases should not need a case probe")
    })
    .expect_err("an existing short alias must protect its selected source");
    assert!(error.contains("would overwrite selected input"), "{error}");
}

#[cfg(windows)]
#[test]
fn output_short_path_aliases_are_collisions() {
    let dir = tempfile::tempdir().unwrap();
    let existing = dir.path().join("data long.parquet");
    std::fs::write(&existing, b"existing output").unwrap();
    let Some(alias) = short_path(&existing) else {
        return;
    };
    if alias == existing {
        return;
    }
    let planned = vec![
        (dir.path().join("first.csv"), job(&existing)),
        (dir.path().join("second.csv"), job(alias)),
    ];
    let error = check_output_collisions(&planned, |_| {
        panic!("file identities should not need a case probe")
    })
    .expect_err("two aliases of one existing output must collide");
    assert!(error.contains("would both write"), "{error}");
}

#[test]
fn case_variant_outputs_collide_where_the_directory_merges_case() {
    let error = check_output_collisions(&case_variant_plan(), |_| true)
        .expect_err("one file for two jobs must be refused before any of them runs");
    assert!(error.contains("would both write"), "{error}");
    assert!(error.contains("data.parquet"), "{error}");
    assert!(error.contains("DATA.parquet"), "{error}");
}

#[test]
fn case_variant_outputs_stay_distinct_where_the_directory_keeps_case() {
    check_output_collisions(&case_variant_plan(), |_| false)
        .expect("two separate files are not a collision");
}

#[test]
fn composed_and_decomposed_outputs_collide_only_on_macos() {
    for reverse in [false, true] {
        let mut planned = vec![
            (PathBuf::from("a.csv"), job("caf\u{e9}.parquet")),
            (PathBuf::from("b.csv"), job("cafe\u{301}.parquet")),
        ];
        if reverse {
            planned.reverse();
        }
        let result = check_output_collisions(&planned, |_| false);
        if cfg!(target_os = "macos") {
            let error = result.expect_err("macOS gives both spellings one file");
            assert!(error.contains("would both write"), "{error}");
            assert!(error.contains("a.csv"), "{error}");
            assert!(error.contains("b.csv"), "{error}");
        } else {
            result.expect("two separate files are not a collision");
        }
    }
}

#[test]
fn a_selected_source_is_protected_from_its_other_spelling_on_macos() {
    let planned = vec![
        (PathBuf::from("data.csv"), job("caf\u{e9}.parquet")),
        (
            PathBuf::from("cafe\u{301}.parquet"),
            Err("unsupported input".to_string().into()),
        ),
    ];
    let result = check_output_collisions(&planned, |_| false);
    if cfg!(target_os = "macos") {
        let error = result.expect_err("macOS gives both spellings one file");
        assert!(error.contains("would overwrite selected input"), "{error}");
    } else {
        result.expect("a distinct file is not overwritten");
    }
}

#[test]
fn one_spelling_planned_twice_never_asks_the_filesystem() {
    let planned = vec![
        (PathBuf::from("a.csv"), job("out.parquet")),
        (PathBuf::from("b.csv"), job("out.parquet")),
    ];
    let error = check_output_collisions(&planned, |_| {
        panic!("an identical spelling is a collision on every filesystem")
    })
    .expect_err("identical outputs must be refused");
    assert!(error.contains("would both write"), "{error}");
}

#[test]
fn one_directory_named_two_ways_is_one_destination() {
    let dir = tempfile::tempdir().unwrap();
    let nested = dir.path().join("sub");
    std::fs::create_dir(&nested).unwrap();
    let planned = vec![
        (PathBuf::from("a.csv"), job(nested.join("out.parquet"))),
        (
            PathBuf::from("b.csv"),
            job(nested.join("..").join("sub").join("out.parquet")),
        ),
    ];

    let error = check_output_collisions(&planned, |_| false)
        .expect_err("the same directory reached two ways is still one destination");
    assert!(error.contains("would both write"), "{error}");
}

// The probe has to track whichever filesystem the host actually has. Proving
// identity by reading the bytes back through the other spelling is a different
// mechanism from the probe's own existence check, so this cross-checks it
// rather than restating it.
#[test]
fn directory_merges_case_matches_the_host_filesystem() {
    let dir = tempfile::tempdir().unwrap();
    let mixed = dir.path().join("MixedCase.probe");
    std::fs::write(&mixed, b"case probe").unwrap();
    let host_merges = std::fs::read(dir.path().join("mixedcase.probe"))
        .map(|bytes| bytes == b"case probe")
        .unwrap_or(false);

    assert_eq!(directory_merges_case(dir.path()), host_merges);
}

#[test]
fn directory_merges_case_falls_back_when_the_directory_is_missing() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(
        directory_merges_case(&dir.path().join("no-such-directory")),
        ASSUMED_MERGES_CASE
    );
}

// The folded key alone would let the case variant displace the first job, and
// the repeat of its spelling would then look new.
#[test]
fn a_repeated_spelling_still_collides_past_a_case_variant() {
    let planned = vec![
        (PathBuf::from("data.csv"), job("data.parquet")),
        (PathBuf::from("DATA.json"), job("DATA.parquet")),
        (PathBuf::from("data.tsv"), job("data.parquet")),
    ];
    let error = check_output_collisions(&planned, |_| false)
        .expect_err("two jobs writing one spelling collide on every filesystem");
    assert!(error.contains("would both write"), "{error}");
    assert!(error.contains("data.tsv"), "{error}");
}

#[cfg(windows)]
#[test]
fn lowercase_expansion_spellings_stay_distinct_where_the_filesystem_keeps_them_apart() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("\u{130}.jsonl"), b"first").unwrap();
    std::fs::write(dir.path().join("i\u{307}.jsonl"), b"second").unwrap();
    assert_eq!(
        std::fs::read(dir.path().join("\u{130}.jsonl")).unwrap(),
        b"first"
    );
    assert_eq!(
        std::fs::read(dir.path().join("i\u{307}.jsonl")).unwrap(),
        b"second"
    );
    let planned = vec![
        (
            dir.path().join("\u{130}.csv"),
            job(dir.path().join("\u{130}.jsonl")),
        ),
        (
            dir.path().join("i\u{307}.json"),
            job(dir.path().join("i\u{307}.jsonl")),
        ),
    ];
    check_output_collisions(&planned, |_| true)
        .expect("filesystem-distinct spellings are not one destination");
}

#[cfg(windows)]
#[test]
fn selected_source_is_not_protected_by_a_lowercase_expansion_spelling() {
    let planned = vec![
        (PathBuf::from("data.csv"), job("\u{130}.parquet")),
        (
            PathBuf::from("i\u{307}.parquet"),
            Err("unsupported input".to_string().into()),
        ),
    ];
    check_output_collisions(&planned, |_| true)
        .expect("a distinct spelling does not protect the selected source");
}

#[cfg(target_os = "linux")]
pub(crate) fn ticker_threads(name: &str) -> usize {
    std::fs::read_dir("/proc/self/task")
        .unwrap()
        .flatten()
        .filter(|task| {
            std::fs::read_to_string(task.path().join("comm")).is_ok_and(|comm| comm.trim() == name)
        })
        .count()
}

#[cfg(target_os = "linux")]
#[test]
fn the_batch_progress_bar_runs_a_ticker_thread_unless_json_hides_it() {
    let hidden = super::execute::batch_progress(3, true, "files", "iqleb-bp-probe");
    assert_eq!(ticker_threads("iqleb-bp-probe"), 0);
    let shown = super::execute::batch_progress(3, false, "files", "iqleb-bp-probe");
    for _ in 0..200 {
        if ticker_threads("iqleb-bp-probe") > 0 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(ticker_threads("iqleb-bp-probe") > 0);
    drop((hidden, shown));
}
