use std::path::{Path, PathBuf};

use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::checksums::hex;
use crate::third_party_notices::frontend;

const USAGE: &str = "\
usage: cargo xtask frontend-sbom [--out <file>] [--root <dir>]

  --out   Write the CycloneDX 1.3 JSON document to this file. Default: stdout.
  --root  Checkout to read. Default: the repository root.

Renders the production closure of pnpm-lock.yaml (the same packages
gen-third-party-notices lists) as iqleb-frontend.cdx.json. Needs only
pnpm-lock.yaml and package.json; a licence is read from node_modules when it is
installed and is NOASSERTION otherwise. Output is deterministic: sorted
components, no timestamp, and a serialNumber derived from the lockfile hash.";

fn purl(name: &str, version: &str) -> String {
    format!("pkg:npm/{}@{version}", name.replace('@', "%40"))
}

fn serial_number(lockfile: &[u8]) -> String {
    let hex = hex(&Sha256::digest(lockfile)[..16]);
    format!(
        "urn:uuid:{}-{}-{}-{}-{}",
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..]
    )
}

fn licence(root: &Path, name: &str, version: &str) -> Value {
    let declared = frontend::package_dir(root, name, version)
        .ok()
        .and_then(|dir| std::fs::read(dir.join("package.json")).ok())
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
        .and_then(|manifest| match manifest.get("license")? {
            Value::String(text) => Some(text.clone()),
            other => other.get("type")?.as_str().map(String::from),
        })
        .filter(|text| !text.trim().is_empty());
    match declared {
        Some(text) if text.contains(' ') => json!({ "expression": text }),
        Some(text) => json!({ "license": { "name": text } }),
        None => json!({ "license": { "name": "NOASSERTION" } }),
    }
}

fn component(root: &Path, name: &str, version: &str) -> Value {
    let reference = purl(name, version);
    let mut component = json!({
        "type": "library",
        "bom-ref": reference,
        "name": name,
        "version": version,
        "purl": reference,
        "licenses": [licence(root, name, version)],
    });
    if let Some((scope, short)) = name.split_once('/') {
        component["group"] = json!(scope);
        component["name"] = json!(short);
    }
    component
}

fn document(root: &Path) -> Result<String, String> {
    let closure = frontend::closure(root)?;
    let lock_path = root.join("pnpm-lock.yaml");
    let lockfile =
        std::fs::read(&lock_path).map_err(|e| format!("{}: {e}", lock_path.display()))?;
    let manifest_path = root.join("package.json");
    let manifest: Value = serde_json::from_slice(
        &std::fs::read(&manifest_path).map_err(|e| format!("{}: {e}", manifest_path.display()))?,
    )
    .map_err(|e| format!("{}: {e}", manifest_path.display()))?;
    let field = |name: &str| {
        manifest
            .get(name)
            .and_then(Value::as_str)
            .ok_or_else(|| format!("{}: missing \"{name}\"", manifest_path.display()))
    };
    let (app_name, app_version) = (field("name")?, field("version")?);
    let bom = json!({
        "bomFormat": "CycloneDX",
        "specVersion": "1.3",
        "serialNumber": serial_number(&lockfile),
        "version": 1,
        "metadata": {
            "component": {
                "type": "application",
                "bom-ref": purl(app_name, app_version),
                "name": app_name,
                "version": app_version,
            }
        },
        "components": closure
            .iter()
            .map(|(name, version)| component(root, name, version))
            .collect::<Vec<_>>(),
    });
    let mut text = serde_json::to_string_pretty(&bom).map_err(|e| e.to_string())?;
    text.push('\n');
    Ok(text)
}

pub(crate) fn run(args: &[String]) -> Result<(), String> {
    let mut out: Option<PathBuf> = None;
    let mut root: Option<PathBuf> = None;
    let mut iter = args.iter();
    while let Some(flag) = iter.next() {
        let mut value = |name: &str| {
            iter.next()
                .map(PathBuf::from)
                .ok_or_else(|| format!("{name} needs a value\n{USAGE}"))
        };
        match flag.as_str() {
            "--out" => out = Some(value("--out")?),
            "--root" => root = Some(value("--root")?),
            other => return Err(format!("unknown flag '{other}'\n{USAGE}")),
        }
    }
    let root = match root {
        Some(root) => root,
        None => crate::repo_root()?,
    };
    let text = document(&root)?;
    match out {
        Some(path) => std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display())),
        None => {
            print!("{text}");
            Ok(())
        }
    }
}
