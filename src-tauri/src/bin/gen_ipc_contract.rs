use std::path::{Path, PathBuf};

const USAGE: &str = "\
usage: cargo run -p iqleb --features ts-export --bin gen-ipc-contract -- [--check] [--out <path>]

  --check  Compare src/ipc.generated.ts against what the Rust IPC contract
           currently renders and fail on any difference, without writing
           anything. The fast preflight profile runs this (via `cargo xtask
           gen-ipc-contract --check`).
  --out    File to (re)write. Default: <repo>/src/ipc.generated.ts.";

fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .ok_or("could not locate the repository root above src-tauri/")?;

    let mut check = false;
    let mut out = repo_root.join("src/ipc.generated.ts");

    let mut args = std::env::args().skip(1);
    while let Some(flag) = args.next() {
        match flag.as_str() {
            "--check" => check = true,
            "--out" => {
                out = PathBuf::from(
                    args.next()
                        .ok_or_else(|| format!("--out needs a value\n{USAGE}"))?,
                );
            }
            other => return Err(format!("unknown flag '{other}'\n{USAGE}")),
        }
    }

    let rendered = iqleb_app_lib::ipc_contract::render();
    if check {
        return iqleb_app_lib::ipc_contract::check_stale(&out, &rendered);
    }

    std::fs::write(&out, &rendered).map_err(|e| format!("writing {}: {e}", out.display()))?;
    println!("Wrote {}", out.display());
    println!("Commit the file if it changed.");
    Ok(())
}
