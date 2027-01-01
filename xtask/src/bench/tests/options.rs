use super::super::runner::{parse, Options};

fn parsed(args: &[&str]) -> Result<Options, String> {
    parse(&args.iter().map(|arg| (*arg).to_owned()).collect::<Vec<_>>())
}

#[test]
fn the_defaults_follow_the_tier() {
    for (tier, iterations) in [("smoke", 3), ("standard", 5), ("large", 3)] {
        let options = parsed(&["--tier", tier]).unwrap();
        assert_eq!(
            (options.iterations, options.warmup),
            (iterations, 1),
            "{tier}"
        );
        assert_eq!(options.modes, ["single", "default"]);
        assert!(!options.cold_cache);
    }
    let options = parsed(&[
        "--iterations",
        "2",
        "--warmup",
        "0",
        "--threads",
        "single",
        "--cold-cache",
        "--group",
        "tabular",
    ])
    .unwrap();
    assert_eq!((options.iterations, options.warmup), (2, 0));
    assert_eq!(options.modes, ["single"]);
    assert!(options.cold_cache);
    assert_eq!(options.group, "tabular");
}

#[test]
fn a_wrong_option_is_named() {
    for (args, named) in [
        (&["--tier", "huge"][..], "tier 'huge'"),
        (&["--group", "fast"], "group 'fast'"),
        (&["--group", "secondary"], "not built yet"),
        (&["--threads", "two"], "thread mode 'two'"),
        (&["--iterations", "0"], "at least 1"),
        (&["--iterations", "x"], "whole number"),
        (&["--tools", "duckdb,excel"], "tool 'excel'"),
        (&["--bin"], "--bin needs a value"),
        (&["--fast"], "flag '--fast'"),
    ] {
        let error = parsed(args).unwrap_err();
        assert!(error.contains(named), "{args:?}: {error}");
    }
}
