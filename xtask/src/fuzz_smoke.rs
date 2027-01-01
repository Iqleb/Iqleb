use std::path::PathBuf;

mod cli;
mod run;
mod seeds;
mod summary;
#[cfg(test)]
mod tests;
mod tools;

pub(crate) use summary::civil_date;

pub(crate) fn run(args: &[String]) -> Result<(), String> {
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("{}", cli::USAGE);
        return Ok(());
    }
    let options = cli::parse(args)?;
    let repo_root = crate::repo_root()?;
    run::run(&options, &repo_root)
}

pub(crate) fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
}
