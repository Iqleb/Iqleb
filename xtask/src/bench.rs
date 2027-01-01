mod corpus;
mod host;
mod render;
mod runner;
mod schema;
mod stats;
mod stress;
#[cfg(test)]
mod tests;
mod tools;
mod workloads;

use std::process::ExitCode;

const USAGE: &str = "\
usage: cargo xtask bench generate [--tier smoke|standard|large] [--corpus-dir <path>] [--force]
       cargo xtask bench run [--tier smoke|standard|large] [--group all|tabular]
           [--threads single|default|both] [--iterations <N>] [--warmup <N>] [--cold-cache]
           [--bin <path>] [--tools <csv>] [--corpus-dir <path>] [--output <path>]
           [--markdown <path>]
       cargo xtask bench stress [--tier smoke|standard|large] [--budgets <csv>]
           [--docker] [--ulimit-probe] [--bin <path>] [--corpus-dir <path>]
           [--output <path>] [--markdown <path>]
       cargo xtask bench render --input <json> [--output <md>]";

enum Stop {
    Usage(String),
    Failed(String),
}

impl From<String> for Stop {
    fn from(message: String) -> Self {
        Self::Failed(message)
    }
}

pub(crate) fn run(args: &[String]) -> ExitCode {
    let result = match args.split_first() {
        Some((name, rest)) if name == "generate" => corpus::generate(rest),
        Some((name, rest)) if name == "run" => runner::run(rest),
        Some((name, rest)) if name == "stress" => stress::run(rest),
        Some((name, rest)) if name == "render" => render::run(rest),
        Some((name, _)) => Err(Stop::Usage(format!("unknown bench subcommand '{name}'"))),
        None => Err(Stop::Usage("a bench subcommand is required".into())),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(Stop::Usage(message)) => {
            eprintln!("error: {message}\n{USAGE}");
            ExitCode::from(2)
        }
        Err(Stop::Failed(message)) => {
            eprintln!("error: {message}");
            ExitCode::FAILURE
        }
    }
}
