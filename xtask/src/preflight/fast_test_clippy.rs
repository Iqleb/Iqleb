pub(super) const PACKAGES: &[(&str, &str)] = &[
    ("core-formats/", "iqleb-formats"),
    ("addons/", "iqleb-addons"),
    ("addon-runner/", "iqleb-addon-runner"),
    ("addon-author/", "iqleb-addon-author"),
    ("core/", "iqleb-core"),
    ("cli/", "iqleb-cli"),
    ("src-tauri/", "iqleb"),
    ("src-tauri/shell-ext/", "iqleb-shell-ext"),
    ("xtask/", "xtask"),
    ("bench/", "iqleb-bench"),
    ("iqleb-image/", "iqleb-image"),
];

pub(super) fn packages(staged: &[String]) -> Vec<&'static str> {
    let mut found = Vec::new();
    for path in staged.iter().filter(|path| path.ends_with(".rs")) {
        let package = PACKAGES
            .iter()
            .filter(|(dir, _)| path.starts_with(dir))
            .max_by_key(|(dir, _)| dir.len())
            .map(|(_, package)| *package);
        if let Some(package) = package.filter(|package| !found.contains(package)) {
            found.push(package);
        }
    }
    found
}

pub(super) fn run(
    staged: &[String],
    cargo: impl FnOnce(&[&str]) -> Result<(), String>,
) -> Result<(), String> {
    let packages = packages(staged);
    if packages.is_empty() {
        return Ok(());
    }
    let mut args = vec!["clippy"];
    for package in packages {
        args.extend(["-p", package]);
    }
    args.extend(["--all-targets", "--locked", "--", "-D", "warnings"]);
    cargo(&args)
}
