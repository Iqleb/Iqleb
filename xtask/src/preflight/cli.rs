use super::other_platform::STEP;
use super::*;

pub(super) fn parse_args(args: &[String]) -> Result<ParseResult, String> {
    let mut profile = None;
    let mut merged = false;
    let mut base = None;
    let mut msrv = false;
    let mut all_steps = false;
    let mut moved_only = None;
    let mut test_threads = None;
    let mut skip = Vec::new();
    let mut allow_skip = Vec::new();
    let mut carry_test = false;
    let mut affected = false;

    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--profile" => {
                let value = iter
                    .next()
                    .ok_or_else(|| format!("--profile needs a value\n{USAGE}"))?;
                set_profile(&mut profile, value)?;
            }
            value if value.starts_with("--profile=") => {
                set_profile(&mut profile, &value["--profile=".len()..])?;
            }
            "--merged" => merged = true,
            "--base" => {
                base = Some(
                    iter.next()
                        .cloned()
                        .ok_or_else(|| format!("--base needs a commit\n{USAGE}"))?,
                );
            }
            "--msrv" => msrv = true,
            "--all-steps" => all_steps = true,
            "--carry-test" => carry_test = true,
            "--affected" => affected = true,
            "--moved-only" => {
                moved_only = Some(
                    iter.next()
                        .cloned()
                        .ok_or_else(|| format!("--moved-only needs a proof file\n{USAGE}"))?,
                );
            }
            "--test-threads" => {
                let value = iter
                    .next()
                    .ok_or_else(|| format!("--test-threads needs a value\n{USAGE}"))?;
                if value.starts_with('-') {
                    return Err(format!(
                        "--test-threads needs a numeric value, but got '{value}'\n{USAGE}"
                    ));
                }
                set_test_threads(&mut test_threads, value)?;
            }
            value if value.starts_with("--test-threads=") => {
                let val = &value["--test-threads=".len()..];
                set_test_threads(&mut test_threads, val)?;
            }
            "--skip" => {
                let value = iter
                    .next()
                    .cloned()
                    .ok_or_else(|| format!("--skip needs a value\n{USAGE}"))?;
                if value.starts_with('-') {
                    return Err(format!(
                        "--skip needs a step name, but got '{value}'\n{USAGE}"
                    ));
                }
                skip.push(value);
            }
            "--allow-skip" => {
                let value = iter
                    .next()
                    .cloned()
                    .ok_or_else(|| format!("--allow-skip needs a step name\n{USAGE}"))?;
                if value != STEP {
                    return Err(format!(
                        "--allow-skip accepts only '{STEP}', but got '{value}'\n{USAGE}"
                    ));
                }
                allow_skip.push(value);
            }
            "--help" | "-h" => return Ok(ParseResult::Help),
            other => return Err(format!("unknown flag '{other}'\n{USAGE}")),
        }
    }

    let options = Options {
        profile: profile.unwrap_or(Profile::Full),
        merged,
        base,
        msrv,
        all_steps,
        moved_only,
        test_threads,
        skip,
        allow_skip,
        carry_test,
        affected,
    };
    validate_options(&options)?;
    Ok(ParseResult::Run(options))
}

pub(super) fn set_test_threads(slot: &mut Option<usize>, value: &str) -> Result<(), String> {
    if slot.is_some() {
        return Err(format!(
            "--test-threads may only be specified once\n{USAGE}"
        ));
    }
    let parsed: usize = value
        .parse()
        .map_err(|_| format!("--test-threads needs a positive integer, got '{value}'\n{USAGE}"))?;
    if parsed == 0 {
        return Err(format!("--test-threads must be greater than zero\n{USAGE}"));
    }
    *slot = Some(parsed);
    Ok(())
}

pub(super) fn set_profile(slot: &mut Option<Profile>, value: &str) -> Result<(), String> {
    if slot.is_some() {
        return Err(format!("--profile may only be specified once\n{USAGE}"));
    }
    *slot = Some(Profile::parse(value)?);
    Ok(())
}

pub(super) fn validate_options(options: &Options) -> Result<(), String> {
    if options.base.is_some() && !options.merged {
        return Err(format!("--base requires --merged\n{USAGE}"));
    }
    if options.profile == Profile::Full {
        return Ok(());
    }

    if options.merged {
        return Err(format!("--merged requires the full profile\n{USAGE}"));
    }
    if options.msrv {
        return Err(format!("--msrv requires the full profile\n{USAGE}"));
    }
    if options.all_steps {
        return Err(format!("--all-steps requires the full profile\n{USAGE}"));
    }
    if options.affected {
        return Err(format!("--affected requires the full profile\n{USAGE}"));
    }
    if options.carry_test {
        return Err(format!("--carry-test requires the full profile\n{USAGE}"));
    }
    if options.moved_only.is_some() {
        return Err(format!("--moved-only requires the full profile\n{USAGE}"));
    }
    if !options.allow_skip.is_empty() {
        return Err(format!("--allow-skip requires the full profile\n{USAGE}"));
    }
    if let Some(step) = options
        .skip
        .iter()
        .find(|step| !options.profile.steps().contains(&step.as_str()))
    {
        return Err(format!(
            "step '{step}' is not part of the fast profile\n{USAGE}"
        ));
    }
    Ok(())
}
