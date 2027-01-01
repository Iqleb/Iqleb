#[cfg(any(test, feature = "cli-docs"))]
use std::io;
use std::path::{Path, PathBuf};

#[cfg(any(test, feature = "cli-docs"))]
use clap::{CommandFactory, ValueEnum};
#[cfg(any(test, feature = "cli-docs"))]
use clap_complete::Shell;

const USAGE: &str = "\
usage: cargo xtask gen-cli-docs [--out-dir <dir>]

  --out-dir  Directory to (re)write completions/ and man/ into.
             Default: repository root.";

pub(crate) fn run(args: &[String]) -> Result<(), String> {
    let repo_root = &crate::repo_root()?;

    let mut out_dir = repo_root.to_path_buf();
    let mut iter = args.iter();
    while let Some(flag) = iter.next() {
        match flag.as_str() {
            "--out-dir" => {
                out_dir = iter
                    .next()
                    .map(PathBuf::from)
                    .ok_or_else(|| format!("--out-dir needs a value\n{USAGE}"))?
            }
            other => return Err(format!("unknown flag '{other}'\n{USAGE}")),
        }
    }

    generate(repo_root, &out_dir, args)
}

#[cfg(not(any(test, feature = "cli-docs")))]
fn generate(repo_root: &Path, _out_dir: &Path, args: &[String]) -> Result<(), String> {
    crate::running_exe::step_aside();
    let status = std::process::Command::new("cargo")
        .args(["run", "--package", "xtask", "--features", "cli-docs"])
        .arg("--manifest-path")
        .arg(repo_root.join("Cargo.toml"))
        .args(["--", "gen-cli-docs"])
        .args(args)
        .status()
        .map_err(|e| format!("failed to execute cargo: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("gen-cli-docs exited with {status}"))
    }
}

#[cfg(any(test, feature = "cli-docs"))]
fn generate(_repo_root: &Path, out_dir: &Path, _args: &[String]) -> Result<(), String> {
    write_all(out_dir).map_err(|e| format!("{e}"))?;
    let cmd = iqleb_cli::Cli::command();
    println!("CLI docs written to {}", out_dir.display());
    println!("  completions/  ({} shells)", Shell::value_variants().len());
    println!(
        "  man/man1/     ({} pages)",
        1 + cmd.get_subcommands().count()
    );
    println!("Commit the result if it changed.");
    Ok(())
}

#[cfg(any(test, feature = "cli-docs"))]
fn write_all(out_dir: &Path) -> io::Result<()> {
    let completions_dir = out_dir.join("completions");
    let man_dir = out_dir.join("man/man1");
    std::fs::create_dir_all(&completions_dir)?;
    std::fs::create_dir_all(&man_dir)?;

    let mut cmd = iqleb_cli::Cli::command();
    let bin_name = cmd.get_name().to_string();

    for &shell in Shell::value_variants() {
        let dir = completions_dir.join(shell.to_string());
        std::fs::create_dir_all(&dir)?;
        clap_complete::generate_to(shell, &mut cmd, &bin_name, &dir)?;
    }

    write_man_pages(&cmd, &bin_name, &man_dir)?;
    Ok(())
}

#[cfg(any(test, feature = "cli-docs"))]
fn write_man_pages(cmd: &clap::Command, bin_name: &str, man_dir: &Path) -> io::Result<()> {
    render_man_page(cmd.clone(), bin_name, man_dir)?;
    for sub in cmd.get_subcommands() {
        let sub_name = format!("{bin_name}-{}", sub.get_name());
        render_man_page(sub.clone(), &sub_name, man_dir)?;
    }
    Ok(())
}

#[cfg(any(test, feature = "cli-docs"))]
fn render_man_page(cmd: clap::Command, name: &str, man_dir: &Path) -> io::Result<()> {
    let named = cmd.name(name.to_string());
    let man = clap_mangen::Man::new(named);
    let mut buffer = Vec::new();
    man.render(&mut buffer)?;
    let normalized = String::from_utf8(buffer)
        .expect("clap_mangen emits UTF-8")
        .lines()
        .map(str::trim_end)
        .collect::<Vec<_>>()
        .join("\n");
    std::fs::write(man_dir.join(format!("{name}.1")), format!("{normalized}\n"))
}

#[cfg(test)]
mod tests;
