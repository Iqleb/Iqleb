use std::process::Command;

const USAGE: &str = "\
usage: cargo xtask gen-ipc-contract [--check] [--out <path>]

  --check  Compare src/ipc.generated.ts against what the Rust IPC contract
           (Tauri command/event names, shared constants, error kinds, and
           DTOs) currently renders, and fail on any difference, without
           writing anything. The fast preflight profile runs this.
  --out    File to (re)write. Default: <repo>/src/ipc.generated.ts.

Runs `cargo run -p iqleb --features ts-export --bin gen-ipc-contract`, which
derives ts_rs::TS on the command/event DTOs and renders
src/ipc.generated.ts. See src-tauri/src/ipc_contract.rs.";

pub(crate) const GENERATOR_ARGS: &[&str] = &[
    "run",
    "-p",
    "iqleb",
    "--features",
    "ts-export",
    "--bin",
    "gen-ipc-contract",
    "--",
];

pub(crate) fn run(args: &[String]) -> Result<(), String> {
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("{USAGE}");
        return Ok(());
    }

    let repo_root = &crate::repo_root()?;

    let status = Command::new("cargo")
        .current_dir(repo_root)
        .args(GENERATOR_ARGS)
        .args(args)
        .status()
        .map_err(|e| {
            format!(
                "failed to run `cargo run -p iqleb --features ts-export --bin \
                 gen-ipc-contract`: {e}"
            )
        })?;

    if status.success() {
        Ok(())
    } else {
        Err(match status.code() {
            Some(code) => format!("gen-ipc-contract exited with code {code}"),
            None => "gen-ipc-contract was terminated by a signal".to_string(),
        })
    }
}
