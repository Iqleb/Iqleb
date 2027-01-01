const WINDOWS: &str = "x86_64-pc-windows-msvc";
const LINUX: &str = "x86_64-unknown-linux-gnu";
const MACOS_ARM64: &str = "aarch64-apple-darwin";
const MACOS_X64: &str = "x86_64-apple-darwin";

pub(crate) struct SbomFile {
    pub(crate) name: &'static str,
    pub(crate) job: &'static str,
    pub(crate) package: &'static str,
    pub(crate) target: &'static str,
}

pub(crate) const SBOM_FILES: [SbomFile; 10] = [
    SbomFile {
        name: "iqleb-cli-windows-x64.cdx.json",
        job: "windows",
        package: "iqleb-cli",
        target: WINDOWS,
    },
    SbomFile {
        name: "iqleb-desktop-windows-x64.cdx.json",
        job: "windows",
        package: "iqleb",
        target: WINDOWS,
    },
    SbomFile {
        name: "iqleb-shell-ext-windows-x64.cdx.json",
        job: "windows",
        package: "iqleb-shell-ext",
        target: WINDOWS,
    },
    SbomFile {
        name: "iqleb-frontend.cdx.json",
        job: "windows",
        package: "pnpm-lock.yaml (production)",
        target: "none",
    },
    SbomFile {
        name: "iqleb-cli-linux-x64.cdx.json",
        job: "linux",
        package: "iqleb-cli",
        target: LINUX,
    },
    SbomFile {
        name: "iqleb-desktop-linux-x64.cdx.json",
        job: "linux",
        package: "iqleb",
        target: LINUX,
    },
    SbomFile {
        name: "iqleb-cli-macos-arm64.cdx.json",
        job: "macos",
        package: "iqleb-cli",
        target: MACOS_ARM64,
    },
    SbomFile {
        name: "iqleb-desktop-macos-arm64.cdx.json",
        job: "macos",
        package: "iqleb",
        target: MACOS_ARM64,
    },
    SbomFile {
        name: "iqleb-cli-macos-x64.cdx.json",
        job: "macos",
        package: "iqleb-cli",
        target: MACOS_X64,
    },
    SbomFile {
        name: "iqleb-desktop-macos-x64.cdx.json",
        job: "macos",
        package: "iqleb",
        target: MACOS_X64,
    },
];

const USAGE: &str = "\
usage: cargo xtask sbom-files [--job <windows|linux|macos>] [--format <names|table>]

  --job     Only the SBOM files this release.yml job produces. Default: all.
  --format  names (default): one file name per line, the list a
            `verify-checksums --expect` call needs. table: name, job, package
            and target, tab separated.

Prints the exact SBOM file set of a release. See docs/engineering/releases.md.";

pub(crate) fn run(args: &[String]) -> Result<(), String> {
    let mut job = None;
    let mut table = false;
    let mut iter = args.iter();
    while let Some(flag) = iter.next() {
        let mut value = |name: &str| {
            iter.next()
                .cloned()
                .ok_or_else(|| format!("{name} needs a value\n{USAGE}"))
        };
        match flag.as_str() {
            "--job" => {
                let given = value("--job")?;
                if !matches!(given.as_str(), "windows" | "linux" | "macos") {
                    return Err(format!("unknown job '{given}'\n{USAGE}"));
                }
                job = Some(given);
            }
            "--format" => match value("--format")?.as_str() {
                "names" => table = false,
                "table" => table = true,
                other => return Err(format!("unknown format '{other}'\n{USAGE}")),
            },
            other => return Err(format!("unknown flag '{other}'\n{USAGE}")),
        }
    }
    for file in SBOM_FILES
        .iter()
        .filter(|file| job.as_deref().is_none_or(|job| file.job == job))
    {
        if table {
            println!(
                "{}\t{}\t{}\t{}",
                file.name, file.job, file.package, file.target
            );
        } else {
            println!("{}", file.name);
        }
    }
    Ok(())
}
