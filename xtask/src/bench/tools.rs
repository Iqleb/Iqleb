use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::{json, Value};

pub(super) const IDS: [&str; 13] = [
    "iqleb",
    "duckdb",
    "polars",
    "pandas_pyarrow",
    "qsv",
    "miller",
    "libreoffice",
    "python_calamine",
    "python_openpyxl",
    "imagemagick",
    "pandoc",
    "tar_zstd",
    "sevenz",
];
const SECONDARY: [&str; 4] = ["imagemagick", "pandoc", "tar_zstd", "sevenz"];
const PYTHONS: [&str; 3] = ["/opt/bench-venv/bin/python3", "python3", "python"];

pub(super) struct Tool {
    pub(super) id: &'static str,
    pub(super) path: PathBuf,
    pub(super) version: String,
    pub(super) skip: Option<String>,
}

impl Tool {
    fn skipped(id: &'static str, reason: String) -> Self {
        Self {
            id,
            path: PathBuf::new(),
            version: String::new(),
            skip: Some(reason),
        }
    }

    pub(super) fn record(&self) -> Value {
        match &self.skip {
            Some(reason) => json!({
                "status": "unavailable", "version": null, "binary_path": null,
                "skip_reason": reason,
            }),
            None => json!({
                "status": "available", "version": self.version,
                "binary_path": self.path.display().to_string(), "skip_reason": null,
            }),
        }
    }
}

pub(super) fn stdout_of(program: &Path, args: &[&str]) -> Option<String> {
    let output = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    (output.status.success() && !text.is_empty()).then_some(text)
}

fn on_path(name: &str) -> Option<PathBuf> {
    let suffix = match name {
        "soffice" if cfg!(windows) => ".com",
        _ => std::env::consts::EXE_SUFFIX,
    };
    let file = format!("{name}{suffix}");
    std::env::split_paths(&std::env::var_os("PATH")?)
        .map(|dir| dir.join(&file))
        .find(|path| path.is_file())
}

fn binary(id: &'static str, name: &str) -> Tool {
    let Some(path) = on_path(name) else {
        return Tool::skipped(id, format!("{name} binary not found on PATH"));
    };
    match stdout_of(&path, &["--version"]) {
        Some(text) => Tool {
            id,
            path,
            version: text.lines().next().unwrap_or_default().to_owned(),
            skip: None,
        },
        None => Tool::skipped(id, format!("{name} --version failed")),
    }
}

fn python(id: &'static str, packages: &[&str]) -> Tool {
    let versions = packages
        .iter()
        .map(|package| format!("m.version('{package}')"))
        .collect::<Vec<_>>()
        .join(", ");
    let imports = packages.join(", ").replace('-', "_");
    let probe = format!(
        "import sys, importlib.metadata as m, {imports}\nprint(sys.executable)\nprint({versions})"
    );
    for name in PYTHONS {
        if let Some(text) = stdout_of(Path::new(name), &["-c", &probe]) {
            if let Some((path, version)) = text.split_once('\n') {
                return Tool {
                    id,
                    path: path.trim().into(),
                    version: version.trim().to_owned(),
                    skip: None,
                };
            }
        }
    }
    Tool::skipped(
        id,
        format!(
            "{} not importable by python3 or python",
            packages.join(" and ")
        ),
    )
}

fn probe(id: &'static str, iqleb: &Path) -> Result<Tool, String> {
    Ok(match id {
        "iqleb" => Tool {
            id,
            path: iqleb.to_owned(),
            version: stdout_of(iqleb, &["--version"])
                .ok_or_else(|| format!("{} --version failed", iqleb.display()))?,
            skip: None,
        },
        "polars" => python(id, &["polars"]),
        "pandas_pyarrow" => python(id, &["pandas", "pyarrow"]),
        "python_calamine" => python(id, &["python-calamine", "pyarrow"]),
        "python_openpyxl" => python(id, &["openpyxl", "pyarrow"]),
        "miller" => binary(id, "mlr"),
        "libreoffice" => binary(id, "soffice"),
        _ => binary(id, id),
    })
}

pub(super) fn probe_all(
    iqleb: &Path,
    chosen: Option<&[String]>,
    group: &str,
) -> Result<Vec<Tool>, String> {
    IDS.into_iter()
        .map(|id| {
            if group == "stress" && !["iqleb", "pandas_pyarrow"].contains(&id) {
                return Ok(Tool::skipped(id, "not used by bench stress".into()));
            }
            if SECONDARY.contains(&id) {
                let reason = match group {
                    "tabular" => "excluded by --group tabular",
                    _ => "its workloads are not built yet",
                };
                return Ok(Tool::skipped(id, reason.into()));
            }
            if id != "iqleb" && chosen.is_some_and(|list| !list.iter().any(|name| name == id)) {
                return Ok(Tool::skipped(id, "excluded by --tools".into()));
            }
            probe(id, iqleb)
        })
        .collect()
}
