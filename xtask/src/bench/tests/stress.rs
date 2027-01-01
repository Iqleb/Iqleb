use serde_json::json;

use super::super::stress::{breaks, cancelled, parse, ran_out, refused, Options, Places};

fn parsed(args: &[&str]) -> Result<Options, String> {
    parse(&args.iter().map(|arg| (*arg).to_owned()).collect::<Vec<_>>())
}

#[test]
fn the_budgets_default_to_the_documented_pair_and_a_wrong_option_is_named() {
    let options = parsed(&[]).unwrap();
    assert_eq!(options.tier, "smoke");
    assert_eq!(options.budgets, [256, 512]);
    assert!(!options.docker && !options.ulimit_probe);
    let options = parsed(&["--budgets", "300, 1024", "--docker", "--ulimit-probe"]).unwrap();
    assert_eq!(options.budgets, [300, 1024]);
    assert!(options.docker && options.ulimit_probe);
    for (args, named) in [
        (&["--budgets", "255"][..], "at least 256, not '255'"),
        (&["--budgets", "256,x"], "not 'x'"),
        (&["--budgets"], "--budgets needs a value"),
        (&["--tier", "huge"], "tier 'huge'"),
        (&["--group", "all"], "flag '--group'"),
    ] {
        let error = parsed(args).unwrap_err();
        assert!(error.contains(named), "{args:?}: {error}");
    }
}

#[test]
fn a_refusal_must_exit_one_and_name_the_floor() {
    let report = |kind: &str, required: &str| {
        json!({"results": [{"errorKind": kind, "errorFields": {"requiredMib": required}}]})
            .to_string()
    };
    assert!(refused(Some(1), &report("needs-memory", "256"), 256).is_ok());
    assert!(refused(Some(0), &report("needs-memory", "256"), 256).is_err());
    assert!(refused(Some(1), &report("write-failed", "256"), 256).is_err());
    assert!(refused(Some(1), &report("needs-memory", "128"), 256).is_err());
    assert!(refused(Some(1), "", 256).is_err());
}

#[test]
fn only_a_finished_clean_conversion_is_a_skipped_cancel() {
    let (sent, refused) = (Ok(()), Err("signal failed".to_owned()));
    let hidden = [".out.parquet.1.iqleb-tmp".to_owned()];
    let output = ["out.parquet".to_owned()];
    for (signal, after, code, left, wanted) in [
        (Some(&sent), Some(40.0), Some(130), &[][..], "ok"),
        (Some(&sent), Some(40.0), Some(130), &hidden, "failed"),
        (Some(&sent), Some(40.0), Some(130), &output, "failed"),
        (Some(&sent), Some(40.0), Some(1), &[], "failed"),
        (Some(&sent), Some(40.0), Some(0), &output, "skip"),
        (Some(&sent), Some(40.0), Some(0), &hidden, "failed"),
        (Some(&sent), Some(1_000.0), Some(0), &output, "failed"),
        (Some(&refused), Some(40.0), Some(0), &output, "skip"),
        (Some(&refused), Some(5_000.0), Some(0), &output, "failed"),
        (None, None, Some(0), &output, "skip"),
        (None, None, Some(101), &[], "failed"),
        (None, None, None, &[], "failed"),
    ] {
        let (status, details) = cancelled(signal, after, code, left);
        assert_eq!(status, wanted, "{after:?} {code:?} {left:?}: {details}");
    }
}

#[test]
fn only_a_kill_or_a_memory_error_counts_as_out_of_memory() {
    assert!(ran_out(Some(137), None, ""));
    assert!(ran_out(None, Some(9), ""));
    assert!(ran_out(Some(1), None, "numpy: MemoryError: 8 GiB"));
    assert!(!ran_out(Some(1), None, "no such column"));
    assert!(!ran_out(None, Some(11), ""));
}

#[test]
fn a_failed_baseline_or_probe_does_not_fail_the_run() {
    let entry =
        |id: &str, tool: &str, status: &str| json!({"id": id, "tool": tool, "status": status});
    assert!(breaks(&entry("stress_csv_to_parquet", "iqleb", "oom")));
    assert!(breaks(&entry("stress_sigint_cancel", "iqleb", "failed")));
    assert!(!breaks(&entry("stress_sigint_cancel", "iqleb", "skip")));
    assert!(!breaks(&entry("stress_csv_to_parquet", "iqleb", "ok")));
    assert!(!breaks(&entry(
        "stress_baseline_pandas_512m",
        "pandas_pyarrow",
        "oom"
    )));
    assert!(!breaks(&entry("stress_ulimit_probe", "iqleb", "failed")));
}

#[test]
fn hidden_output_and_stdin_files_are_leftovers_and_a_result_is_not() {
    let dir = tempfile::tempdir().unwrap();
    let places = Places::fresh(dir.path()).unwrap();
    std::fs::write(places.out.join("out.parquet"), "x").unwrap();
    assert!(places.leftovers().is_empty());
    std::fs::write(places.out.join(".out.parquet.1.iqleb-tmp"), "x").unwrap();
    std::fs::write(places.out.join("iqleb-stdin-1"), "x").unwrap();
    std::fs::create_dir(places.temp.join("deep")).unwrap();
    std::fs::write(places.temp.join("deep/spill"), "x").unwrap();
    let mut left = places.leftovers();
    left.sort();
    assert_eq!(left, [".out.parquet.1.iqleb-tmp", "iqleb-stdin-1", "spill"]);
    assert!(Places::fresh(dir.path()).unwrap().leftovers().is_empty());
}

#[test]
fn a_folder_that_cannot_be_emptied_stops_the_run() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("out"), "a file").unwrap();
    let error = Places::fresh(dir.path()).err().unwrap();
    assert!(error.starts_with("emptying "), "{error}");
}
