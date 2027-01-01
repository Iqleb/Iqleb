use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::ExitCode;

use iqleb_bench::real_scale::{generate, metadata_json, validate, Expected, Tier};

const USAGE: &str = "\
usage: iqleb_bench_corpus generate --tier <smoke|standard|large> --output-dir <dir> [--force]
       iqleb_bench_corpus validate --format <parquet|arrow|csv|tsv|jsonl|sqlite> --path <file>
                          --expected-rows <u64> --expected-cols <u64> [--table-count <u64>]";

enum Request {
    Generate(Tier, PathBuf, bool),
    Validate(String, PathBuf, Expected),
}

fn number(flag: &str, text: &str) -> Result<u64, String> {
    text.parse()
        .map_err(|_| format!("{flag} needs a whole number, not '{text}'"))
}

fn parse(args: &[String]) -> Result<Request, String> {
    let (command, rest) = args.split_first().ok_or("a subcommand is required")?;
    let known: &[&str] = match command.as_str() {
        "generate" => &["--tier", "--output-dir"],
        "validate" => &[
            "--format",
            "--path",
            "--expected-rows",
            "--expected-cols",
            "--table-count",
        ],
        _ => return Err(format!("unknown subcommand '{command}'")),
    };
    let mut values = BTreeMap::new();
    let mut force = false;
    let mut flags = rest.iter();
    while let Some(flag) = flags.next() {
        if command == "generate" && flag == "--force" {
            force = true;
        } else if known.contains(&flag.as_str()) {
            let value = flags.next().ok_or(format!("{flag} needs a value"))?;
            values.insert(flag.as_str(), value.as_str());
        } else {
            return Err(format!("unknown flag '{flag}'"));
        }
    }
    let required = |flag: &str| {
        values
            .get(flag)
            .copied()
            .ok_or(format!("{flag} is required"))
    };
    if command == "generate" {
        let name = required("--tier")?;
        let tier = Tier::parse(name).ok_or(format!("unknown tier '{name}'"))?;
        return Ok(Request::Generate(
            tier,
            required("--output-dir")?.into(),
            force,
        ));
    }
    Ok(Request::Validate(
        required("--format")?.into(),
        required("--path")?.into(),
        Expected {
            rows: number("--expected-rows", required("--expected-rows")?)?,
            columns: number("--expected-cols", required("--expected-cols")?)?,
            tables: values
                .get("--table-count")
                .map(|text| number("--table-count", text))
                .transpose()?,
        },
    ))
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let request = match parse(&args) {
        Ok(request) => request,
        Err(message) => {
            eprintln!("iqleb_bench_corpus: {message}\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    let result = match request {
        Request::Generate(tier, dir, force) => generate(tier, &dir, force)
            .map(|fixtures| metadata_json(tier, &fixtures))
            .map_err(|error| error.to_string()),
        Request::Validate(format, path, expected) => {
            validate(&format, &path, &expected).map(|details| details + "\n")
        }
    };
    match result {
        Ok(text) => {
            print!("{text}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("iqleb_bench_corpus: {error}");
            ExitCode::FAILURE
        }
    }
}
