use std::path::{Path, PathBuf};

use iqleb_formats::{
    addon_input, routes, InputFormat, OutputFormat, ADDON_FORMATS, ADDON_ROUTES,
    COMPRESSION_EXTENSIONS, DECOMPRESSED_INPUT_EXTENSIONS, INPUT_EXTENSIONS, KNOWN_UNSUPPORTED,
    UNLISTED_INPUT_EXTENSIONS,
};
use serde_json::{json, Map, Value};

use crate::frontend_formats::family_tag;

const USAGE: &str = "\
usage: cargo xtask gen-site-data [--check | --release <x.y.z> | --check-released <x.y.z>]
           [--out <path>]";

const ADDON_PLATFORMS: &[&str] = &["linux-x64"];
const HTML_TABLES: &str = "html-tables";

enum Mode {
    Write,
    Check,
    Release(String),
    CheckReleased(String),
}

type Version = (u64, u64, u64);

pub(crate) fn run(args: &[String]) -> Result<(), String> {
    let mut mode = None;
    let mut out = None;
    let mut iter = args.iter();
    while let Some(flag) = iter.next() {
        let mut value = || {
            iter.next()
                .cloned()
                .ok_or_else(|| format!("{flag} needs a value\n{USAGE}"))
        };
        let next = match flag.as_str() {
            "--check" => Mode::Check,
            "--release" => Mode::Release(value()?),
            "--check-released" => Mode::CheckReleased(value()?),
            "--out" => {
                out = Some(PathBuf::from(value()?));
                continue;
            }
            other => return Err(format!("unknown flag '{other}'\n{USAGE}")),
        };
        if mode.replace(next).is_some() {
            return Err(format!(
                "give only one of --check, --release and --check-released\n{USAGE}"
            ));
        }
    }
    let out = match out {
        Some(out) => out,
        None => crate::repo_root()?.join("website/data/formats.json"),
    };

    match mode.unwrap_or(Mode::Write) {
        Mode::Write => write(&out, &render(&previous(&out)?)),
        Mode::Check => check_stale(&out, &pretty(&render(&previous(&out)?))?),
        Mode::Release(version) => {
            parse_version(&version)?;
            let mut data = render(&previous(&out)?);
            for (_, entry) in since_entries(&mut data) {
                if entry["since"].is_null() {
                    entry["since"] = json!(version);
                }
            }
            write(&out, &data)
        }
        Mode::CheckReleased(version) => check_released(&out, &version),
    }
}

fn previous(path: &Path) -> Result<Value, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => {
            serde_json::from_str(&text).map_err(|e| format!("parsing {}: {e}", path.display()))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Value::Null),
        Err(e) => Err(format!("reading {}: {e}", path.display())),
    }
}

fn pretty(data: &Value) -> Result<String, String> {
    serde_json::to_string_pretty(data)
        .map(|text| text + "\n")
        .map_err(|e| format!("rendering site data: {e}"))
}

fn write(path: &Path, data: &Value) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("creating {}: {e}", parent.display()))?;
    }
    std::fs::write(path, pretty(data)?).map_err(|e| format!("writing {}: {e}", path.display()))?;
    println!("Wrote {}", path.display());
    Ok(())
}

fn check_stale(path: &Path, rendered: &str) -> Result<(), String> {
    let existing = std::fs::read_to_string(path).map_err(|_| {
        format!(
            "{} is missing — run `cargo xtask gen-site-data` and commit it",
            path.display()
        )
    })?;
    if existing.replace("\r\n", "\n") == rendered {
        println!("{} is up to date", path.display());
        Ok(())
    } else {
        Err(format!(
            "{} has drifted from iqleb_formats — run `cargo xtask gen-site-data` \
             and commit the result",
            path.display()
        ))
    }
}

fn parse_version(version: &str) -> Result<Version, String> {
    let parts: Option<Vec<u64>> = version
        .split('.')
        .map(|part| {
            part.bytes()
                .all(|byte| byte.is_ascii_digit())
                .then(|| part.parse().ok())
                .flatten()
        })
        .collect();
    match parts.as_deref() {
        Some(&[major, minor, patch]) => Ok((major, minor, patch)),
        _ => Err(format!("'{version}' is not an x.y.z version\n{USAGE}")),
    }
}

fn check_released(path: &Path, version: &str) -> Result<(), String> {
    let released = parse_version(version)?;
    let mut data = render(&previous(path)?);
    let mut offenders = Vec::new();
    for (name, entry) in since_entries(&mut data) {
        match entry["since"].as_str() {
            Some(since) if parse_version(since)? <= released => {}
            Some(since) => offenders.push(format!("{name} (since {since})")),
            None => offenders.push(format!("{name} (no release)")),
        }
    }
    if offenders.is_empty() {
        println!("{}: every key is in {version}", path.display());
        Ok(())
    } else {
        Err(format!(
            "{} has keys not released by {version} — run `cargo xtask gen-site-data --release \
             {version}` for new ones: {}",
            path.display(),
            offenders.join(", ")
        ))
    }
}

fn since_entries(data: &mut Value) -> Vec<(String, &mut Value)> {
    let mut found = Vec::new();
    if let Value::Object(root) = data {
        for (section, value) in root {
            let (section, value) = match section.as_str() {
                "extensions" | "optionInputs" | "addons" => (section.as_str(), value),
                "wrappers" => ("wrappers.extensions", &mut value["extensions"]),
                _ => continue,
            };
            if let Value::Object(entries) = value {
                for (key, entry) in entries {
                    found.push((format!("{section}.{key}"), entry));
                }
            }
        }
    }
    found
}

fn render(previous: &Value) -> Value {
    let since = |section: &str, key: &str| {
        previous
            .pointer(&format!("/{section}/{key}/since"))
            .cloned()
            .unwrap_or(Value::Null)
    };
    json!({
        "schema": 1,
        "formats": formats(),
        "outputs": outputs(),
        "extensions": extensions(&since),
        "optionInputs": option_inputs(&since),
        "wrappers": wrappers(&since),
        "addons": addons(&since),
        "unsupported": unsupported(),
    })
}

fn format_key(format: InputFormat) -> String {
    format!("{format:?}").to_lowercase()
}

fn formats() -> Map<String, Value> {
    InputFormat::ALL
        .into_iter()
        .map(|format| {
            let routes: Vec<Value> = routes(format)
                .iter()
                .map(|route| {
                    json!({
                        "to": route.output.token(),
                        "maturity": route.maturity.token(),
                    })
                })
                .collect();
            let entry = json!({
                "label": format.label(),
                "family": family_tag(format.family()),
                "routes": routes,
            });
            (format_key(format), entry)
        })
        .collect()
}

fn outputs() -> Map<String, Value> {
    let mut outputs: Map<String, Value> = OutputFormat::ALL
        .into_iter()
        .map(|output| (output.token().to_string(), json!(output.menu_label())))
        .collect();
    for route in ADDON_ROUTES {
        if !outputs.contains_key(route.output) {
            let name = iqleb_formats::addon_format(route.output)
                .map_or(route.output, |format| format.name);
            outputs.insert(route.output.to_string(), json!(format!("to {name}")));
        }
    }
    outputs
}

fn extensions(since: &impl Fn(&str, &str) -> Value) -> Map<String, Value> {
    INPUT_EXTENSIONS
        .iter()
        .chain(UNLISTED_INPUT_EXTENSIONS)
        .filter(|extension| **extension != HTML_TABLES)
        .filter_map(|extension| {
            let format = InputFormat::from_extension(extension)?;
            let mut entry = Map::new();
            entry.insert("format".into(), json!(format_key(format)));
            if format == InputFormat::Fwf {
                entry.insert("option".into(), json!("--fixed-widths <LAYOUT>"));
            }
            entry.insert("since".into(), since("extensions", extension));
            Some((extension.to_string(), Value::Object(entry)))
        })
        .collect()
}

fn option_inputs(since: &impl Fn(&str, &str) -> Value) -> Value {
    let applies_to: Vec<&str> = INPUT_EXTENSIONS
        .iter()
        .copied()
        .filter(|extension| InputFormat::from_extension(extension) == Some(InputFormat::Html))
        .collect();
    json!({
        HTML_TABLES: {
            "format": format_key(InputFormat::HtmlTables),
            "appliesTo": applies_to,
            "option": format!("--from {HTML_TABLES}"),
            "since": since("optionInputs", HTML_TABLES),
        }
    })
}

fn wrappers(since: &impl Fn(&str, &str) -> Value) -> Value {
    let extensions: Map<String, Value> = COMPRESSION_EXTENSIONS
        .iter()
        .map(|extension| {
            let alone = PathBuf::from(format!("file.{extension}"));
            let entry = json!({
                "standalone": InputFormat::from_path(&alone).is_ok(),
                "since": since("wrappers/extensions", extension),
            });
            (extension.to_string(), entry)
        })
        .collect();
    json!({ "reads": DECOMPRESSED_INPUT_EXTENSIONS, "extensions": extensions })
}

fn addons(since: &impl Fn(&str, &str) -> Value) -> Map<String, Value> {
    ADDON_FORMATS
        .iter()
        .flat_map(|format| {
            format
                .input_extensions
                .iter()
                .filter(|extension| addon_input(extension) == Some(format))
                .map(move |extension| {
                    let to: Vec<&str> = ADDON_ROUTES
                        .iter()
                        .filter(|route| route.input == format.token)
                        .map(|route| route.output)
                        .collect();
                    let entry = json!({
                        "name": format.name,
                        "to": to,
                        "platforms": ADDON_PLATFORMS,
                        "since": since("addons", extension),
                    });
                    (extension.to_string(), entry)
                })
        })
        .collect()
}

fn unsupported() -> Map<String, Value> {
    KNOWN_UNSUPPORTED
        .iter()
        .flat_map(|known| {
            known.extensions.iter().map(move |extension| {
                let entry = json!({ "name": known.name, "reason": known.reason.id() });
                (extension.to_string(), entry)
            })
        })
        .collect()
}
