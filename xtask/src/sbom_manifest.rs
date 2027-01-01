use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::checksums::hash_file;
use crate::sbom_files::{SbomFile, SBOM_FILES};

const VERSION: &str = env!("CARGO_PKG_VERSION");
const APP_NAME: &str = "iqleb";
const TARGET_PROPERTY: &str = "cdx:rustc:sbom:target:triple";

const CLI_WINDOWS: &str = "iqleb-cli-windows-x64.cdx.json";
const DESKTOP_WINDOWS: &str = "iqleb-desktop-windows-x64.cdx.json";
const SHELL_EXT: &str = "iqleb-shell-ext-windows-x64.cdx.json";
const FRONTEND: &str = "iqleb-frontend.cdx.json";
const CLI_LINUX: &str = "iqleb-cli-linux-x64.cdx.json";
const DESKTOP_LINUX: &str = "iqleb-desktop-linux-x64.cdx.json";
const CLI_MACOS_ARM64: &str = "iqleb-cli-macos-arm64.cdx.json";
const DESKTOP_MACOS_ARM64: &str = "iqleb-desktop-macos-arm64.cdx.json";
const CLI_MACOS_X64: &str = "iqleb-cli-macos-x64.cdx.json";
const DESKTOP_MACOS_X64: &str = "iqleb-desktop-macos-x64.cdx.json";

struct Artifact {
    prefix: &'static str,
    suffix: &'static str,
    required: bool,
    sboms: &'static [&'static str],
}

const ARTIFACTS: [Artifact; 8] = [
    Artifact {
        prefix: "Iqleb_",
        suffix: "_x64-setup.exe",
        required: true,
        sboms: &[CLI_WINDOWS, DESKTOP_WINDOWS, SHELL_EXT, FRONTEND],
    },
    Artifact {
        prefix: "",
        suffix: "iqleb-windows-x64.zip",
        required: true,
        sboms: &[DESKTOP_WINDOWS, SHELL_EXT, FRONTEND],
    },
    Artifact {
        prefix: "",
        suffix: "iqleb-cli-x64.exe",
        required: true,
        sboms: &[CLI_WINDOWS],
    },
    Artifact {
        prefix: "Iqleb_",
        suffix: "_amd64.deb",
        required: true,
        sboms: &[CLI_LINUX, DESKTOP_LINUX, FRONTEND],
    },
    Artifact {
        prefix: "Iqleb_",
        suffix: "_amd64.AppImage",
        required: false,
        sboms: &[DESKTOP_LINUX, FRONTEND],
    },
    Artifact {
        prefix: "",
        suffix: "iqleb-cli-x64.tar.gz",
        required: true,
        sboms: &[CLI_LINUX],
    },
    Artifact {
        prefix: "Iqleb_",
        suffix: "_universal.dmg",
        required: true,
        sboms: &[
            CLI_MACOS_ARM64,
            CLI_MACOS_X64,
            DESKTOP_MACOS_ARM64,
            DESKTOP_MACOS_X64,
            FRONTEND,
        ],
    },
    Artifact {
        prefix: "",
        suffix: "iqleb-cli-macos-universal.tar.gz",
        required: true,
        sboms: &[CLI_MACOS_ARM64, CLI_MACOS_X64],
    },
];

const NOT_ARTIFACTS: [&str; 3] = ["SHA256SUMS", "LICENSE", "THIRD-PARTY-NOTICES.md"];

const USAGE: &str = "\
usage: cargo xtask sbom-manifest --dir <dir> --source-sha <sha> --out <file>
           [--without-macos]

  --dir         Directory holding every release deliverable and SBOM file of
                all three release.yml build jobs.
  --source-sha  Full commit id the deliverables were built from.
  --out         Write the JSON manifest here. Run before `sha256sums`, so the
                manifest itself is checksummed.
  --without-macos
                The release has no macOS files, because that build failed.

Records the source commit, app version, each deliverable's SHA-256 and the SBOM
files that cover it, and each SBOM file's package, target, features and SHA-256.
Fails when a deliverable or SBOM file is missing, when a file in <dir> maps to
nothing, or when an SBOM names another package, version or target than its file
name claims. See docs/engineering/releases.md.";

impl Artifact {
    fn name(&self) -> String {
        if self.prefix.is_empty() {
            self.suffix.to_string()
        } else {
            format!("{}{VERSION}{}", self.prefix, self.suffix)
        }
    }

    fn is_macos(&self) -> bool {
        self.sboms
            .iter()
            .any(|name| [CLI_MACOS_ARM64, DESKTOP_MACOS_ARM64].contains(name))
    }
}

fn check_identity(path: &Path, file: &SbomFile) -> Result<(), String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let bom: Value =
        serde_json::from_slice(&bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    let metadata = &bom["metadata"];
    let rust = file.name != FRONTEND;
    let mut expected = vec![
        (
            "package",
            if rust { file.package } else { APP_NAME },
            metadata["component"]["name"].as_str(),
        ),
        (
            "version",
            VERSION,
            metadata["component"]["version"].as_str(),
        ),
    ];
    if rust {
        let target = metadata["properties"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|property| property["name"] == TARGET_PROPERTY)
            .and_then(|property| property["value"].as_str());
        expected.push(("target", file.target, target));
    }
    for (what, wanted, found) in expected {
        if found != Some(wanted) {
            return Err(format!(
                "{}: {what} is {}, expected {wanted}",
                file.name,
                found.unwrap_or("absent")
            ));
        }
    }
    Ok(())
}

fn file_names(dir: &Path) -> Result<BTreeSet<String>, String> {
    let failed = |e: std::io::Error| format!("{}: {e}", dir.display());
    std::fs::read_dir(dir)
        .map_err(failed)?
        .map(|entry| Ok(entry.map_err(failed)?.file_name().to_string_lossy().into()))
        .collect()
}

fn manifest(dir: &Path, source_sha: &str, out: &Path, macos: bool) -> Result<String, String> {
    let mut unmapped = file_names(dir)?;
    for name in NOT_ARTIFACTS {
        unmapped.remove(name);
    }
    if let Some(name) = out.file_name() {
        unmapped.remove(&*name.to_string_lossy());
    }

    let mut absent = Vec::new();
    let mut sboms = Vec::new();
    for file in SBOM_FILES
        .iter()
        .filter(|file| macos || file.job != "macos")
    {
        if !unmapped.remove(file.name) {
            absent.push(file.name.to_string());
            continue;
        }
        let path = dir.join(file.name);
        check_identity(&path, file)?;
        sboms.push(json!({
            "name": file.name,
            "package": file.package,
            "target": file.target,
            "features": "default",
            "sha256": hash_file(&path)?,
        }));
    }

    let mut artifacts = Vec::new();
    for artifact in ARTIFACTS
        .iter()
        .filter(|artifact| macos || !artifact.is_macos())
    {
        let name = artifact.name();
        if !unmapped.remove(&name) {
            if artifact.required {
                absent.push(name);
            }
            continue;
        }
        artifacts.push(json!({
            "name": name,
            "sha256": hash_file(&dir.join(&name))?,
            "sboms": artifact.sboms,
        }));
    }

    if !absent.is_empty() {
        return Err(format!("{} lacks: {}", dir.display(), absent.join(", ")));
    }
    if !unmapped.is_empty() {
        return Err(format!(
            "no SBOM mapping for: {}",
            unmapped.into_iter().collect::<Vec<_>>().join(", ")
        ));
    }

    let document = json!({
        "sourceSha": source_sha,
        "appVersion": VERSION,
        "artifacts": artifacts,
        "sboms": sboms,
    });
    let mut text = serde_json::to_string_pretty(&document).map_err(|e| e.to_string())?;
    text.push('\n');
    Ok(text)
}

pub(crate) fn run(args: &[String]) -> Result<(), String> {
    let (mut dir, mut source_sha, mut out, mut macos) = (None, None, None, true);
    let mut iter = args.iter();
    while let Some(flag) = iter.next() {
        let mut value = |name: &str| {
            iter.next()
                .cloned()
                .ok_or_else(|| format!("{name} needs a value\n{USAGE}"))
        };
        match flag.as_str() {
            "--dir" => dir = Some(PathBuf::from(value("--dir")?)),
            "--source-sha" => source_sha = Some(value("--source-sha")?),
            "--out" => out = Some(PathBuf::from(value("--out")?)),
            "--without-macos" => macos = false,
            other => return Err(format!("unknown flag '{other}'\n{USAGE}")),
        }
    }
    let dir = dir.ok_or_else(|| format!("--dir is required\n{USAGE}"))?;
    let source_sha = source_sha.ok_or_else(|| format!("--source-sha is required\n{USAGE}"))?;
    let out = out.ok_or_else(|| format!("--out is required\n{USAGE}"))?;
    if source_sha.len() != 40 || !source_sha.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(format!("--source-sha must be a full commit id\n{USAGE}"));
    }
    let text = manifest(&dir, &source_sha, &out, macos)?;
    std::fs::write(&out, text).map_err(|e| format!("{}: {e}", out.display()))
}
