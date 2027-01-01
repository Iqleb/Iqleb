use crate::fuzz_smoke::cli::{parse, Budget};

fn args(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

#[test]
fn minutes_are_split_across_the_targets() {
    let options = parse(&args(&["--minutes", "6"])).unwrap();
    assert_eq!(options.budget, Budget::Minutes(6));
    assert_eq!(options.budget.seconds_per_target(12), 30);
    assert_eq!(options.budget.seconds_per_target(0), 360);
}

#[test]
fn a_share_below_one_second_is_one_second() {
    assert_eq!(Budget::Minutes(1).seconds_per_target(1000), 1);
}

#[test]
fn per_target_seconds_are_not_divided() {
    let options = parse(&args(&["--per-target-seconds", "45"])).unwrap();
    assert_eq!(options.budget.seconds_per_target(9), 45);
}

#[test]
fn defaults_limit_memory_and_use_conformance_seeds() {
    let options = parse(&args(&["--minutes", "1"])).unwrap();
    assert_eq!(options.rss_mb, 2048);
    assert_eq!(options.timeout_secs, 20);
    assert!(options.conformance_seeds);
    assert!(options.targets.is_empty());
}

#[test]
fn flags_are_read() {
    let options = parse(&args(&[
        "--per-target-seconds",
        "5",
        "--targets",
        "avro_read,pdf_to_docx",
        "--rss-mb",
        "512",
        "--timeout-secs",
        "3",
        "--seeds",
        "fixtures",
        "--artifacts",
        "/x/a",
        "--corpus-cache",
        "/x/c",
        "--fuzz-dir",
        "/x/f",
    ]))
    .unwrap();
    assert_eq!(options.targets, ["avro_read", "pdf_to_docx"]);
    assert_eq!((options.rss_mb, options.timeout_secs), (512, 3));
    assert!(!options.conformance_seeds);
    assert_eq!(options.artifacts.unwrap().to_str(), Some("/x/a"));
    assert_eq!(options.corpus_cache.unwrap().to_str(), Some("/x/c"));
    assert_eq!(options.fuzz_dir.unwrap().to_str(), Some("/x/f"));
}

#[test]
fn bad_arguments_are_refused() {
    for bad in [
        &[][..],
        &["--minutes", "0"],
        &["--minutes", "x"],
        &["--minutes"],
        &["--minutes", "1", "--per-target-seconds", "2"],
        &["--minutes", "1", "--rss-mb", "0"],
        &["--minutes", "1", "--seeds", "all"],
        &["--minutes", "1", "--targets", ","],
        &["--minutes", "1", "--surprise"],
    ] {
        assert!(parse(&args(bad)).is_err(), "{bad:?}");
    }
}

#[test]
fn the_last_seeds_flag_wins_in_either_order() {
    for (first, last, conformance) in [
        ("conformance", "fixtures", false),
        ("fixtures", "conformance", true),
    ] {
        let list = ["--minutes", "1", "--seeds", first, "--seeds", last];
        let options = parse(&args(&list)).unwrap();
        assert_eq!(options.conformance_seeds, conformance, "{list:?}");
    }
}
