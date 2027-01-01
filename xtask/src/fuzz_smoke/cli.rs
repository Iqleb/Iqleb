use std::path::PathBuf;

pub(crate) const USAGE: &str = "\
usage: cargo xtask fuzz-smoke (--minutes <N> | --per-target-seconds <S>) \\
           [--targets <a,b,...>] [--rss-mb <N>] [--timeout-secs <N>] \\
           [--seeds <conformance|fixtures>] [--corpus-cache <dir>] \\
           [--artifacts <dir>] [--fuzz-dir <dir>]

  Runs libFuzzer targets from core/fuzz under nightly and cargo-fuzz, which
  are developer tools and never product dependencies. --minutes is the total
  budget split evenly across the targets run.

  Each target starts from its committed seeds plus, with --seeds conformance
  (the default), the cached pinned conformance files of its format, copied to a
  temporary corpus and never into the repository. Defaults: --rss-mb 2048,
  --timeout-secs 20.

  A crash is minimised with `cargo fuzz tmin` into $IQLEB_FUZZ_ARTIFACTS
  (default: the user cache directory, outside the repository) and only a generic
  class (panic, oom, timeout, stack-overflow, crash) is printed. Exit status is
  non-zero when any crash exists. The summary is written to
  target/fuzz-smoke/<date>.md.";

const DEFAULT_RSS_MB: u64 = 2048;
const DEFAULT_TIMEOUT_SECS: u64 = 20;

#[derive(Debug, PartialEq)]
pub(crate) enum Budget {
    Minutes(u64),
    PerTargetSeconds(u64),
}

impl Budget {
    pub(crate) fn seconds_per_target(&self, targets: usize) -> u64 {
        match self {
            Budget::Minutes(minutes) => (minutes * 60 / targets.max(1) as u64).max(1),
            Budget::PerTargetSeconds(seconds) => *seconds,
        }
    }
}

#[derive(Debug, PartialEq)]
pub(crate) struct Options {
    pub budget: Budget,
    pub targets: Vec<String>,
    pub rss_mb: u64,
    pub timeout_secs: u64,
    pub conformance_seeds: bool,
    pub corpus_cache: Option<PathBuf>,
    pub artifacts: Option<PathBuf>,
    pub fuzz_dir: Option<PathBuf>,
}

fn positive(flag: &str, value: &str) -> Result<u64, String> {
    value
        .parse::<u64>()
        .ok()
        .filter(|n| *n > 0)
        .ok_or_else(|| format!("{flag} needs a positive whole number, got {value:?}"))
}

pub(crate) fn parse(args: &[String]) -> Result<Options, String> {
    let mut budget = None;
    let mut options = Options {
        budget: Budget::Minutes(0),
        targets: Vec::new(),
        rss_mb: DEFAULT_RSS_MB,
        timeout_secs: DEFAULT_TIMEOUT_SECS,
        conformance_seeds: true,
        corpus_cache: None,
        artifacts: None,
        fuzz_dir: None,
    };
    let mut iter = args.iter();
    while let Some(flag) = iter.next() {
        let mut value = || {
            iter.next()
                .cloned()
                .ok_or_else(|| format!("{flag} needs a value"))
        };
        match flag.as_str() {
            "--minutes" | "--per-target-seconds" => {
                if budget.is_some() {
                    return Err("give exactly one of --minutes and --per-target-seconds".into());
                }
                let n = positive(flag, &value()?)?;
                budget = Some(if flag == "--minutes" {
                    Budget::Minutes(n)
                } else {
                    Budget::PerTargetSeconds(n)
                });
            }
            "--targets" => {
                options.targets = value()?
                    .split(',')
                    .filter(|name| !name.is_empty())
                    .map(str::to_owned)
                    .collect();
                if options.targets.is_empty() {
                    return Err("--targets needs at least one target name".into());
                }
            }
            "--rss-mb" => options.rss_mb = positive(flag, &value()?)?,
            "--timeout-secs" => options.timeout_secs = positive(flag, &value()?)?,
            "--seeds" => match value()?.as_str() {
                "conformance" => options.conformance_seeds = true,
                "fixtures" => options.conformance_seeds = false,
                other => {
                    return Err(format!(
                        "--seeds takes conformance or fixtures, got {other:?}"
                    ))
                }
            },
            "--corpus-cache" => options.corpus_cache = Some(value()?.into()),
            "--artifacts" => options.artifacts = Some(value()?.into()),
            "--fuzz-dir" => options.fuzz_dir = Some(value()?.into()),
            other => return Err(format!("unknown fuzz-smoke argument {other:?}\n\n{USAGE}")),
        }
    }
    options.budget =
        budget.ok_or_else(|| format!("give --minutes or --per-target-seconds\n\n{USAGE}"))?;
    Ok(options)
}
