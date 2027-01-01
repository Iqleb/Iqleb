use std::path::Path;

use super::graph::Package;

pub(super) struct Texts {
    pub(super) licenses: Vec<(String, String)>,
    pub(super) notices: Vec<(String, String)>,
}

pub(super) fn read_text(path: &Path) -> Result<String, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(String::from_utf8_lossy(&bytes).replace("\r\n", "\n"))
}

pub(super) fn texts(package: &Package) -> Result<Texts, String> {
    let mut names: Vec<String> = std::fs::read_dir(&package.dir)
        .map_err(|e| format!("{}: {e}", package.dir.display()))?
        .filter_map(Result::ok)
        .filter(|entry| entry.path().is_file())
        .filter_map(|entry| entry.file_name().into_string().ok())
        .collect();
    names.sort();
    let starts = |name: &str, prefixes: &[&str]| {
        let upper = name.to_ascii_uppercase();
        prefixes.iter().any(|prefix| upper.starts_with(prefix))
    };
    let mut licenses = Vec::new();
    for name in names
        .iter()
        .filter(|n| starts(n, &["LICENSE", "LICENCE", "COPYING", "UNLICENSE"]))
        .filter(|n| !n.ends_with(".spdx"))
    {
        licenses.push((name.clone(), read_text(&package.dir.join(name))?));
    }
    if let Some(file) = &package.license_file {
        let path = package.dir.join(file);
        let name = file.rsplit('/').next().unwrap_or(file).to_string();
        if path.is_file() && !licenses.iter().any(|(n, _)| *n == name) {
            licenses.push((name, read_text(&path)?));
        }
    }
    let mut notices = Vec::new();
    for name in names.iter().filter(|n| starts(n, &["NOTICE"])) {
        notices.push((name.clone(), read_text(&package.dir.join(name))?));
    }
    Ok(Texts { licenses, notices })
}

pub(super) fn is_copyright_line(line: &str) -> bool {
    let line = line.trim();
    let after_mark = |mark: &str| {
        line.strip_prefix(mark)
            .map(str::trim_start)
            .is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()))
    };
    let notice = line.starts_with("Copyright")
        || line.starts_with('\u{a9}')
        || after_mark("(c)")
        || after_mark("(C)");
    let lower = line.to_ascii_lowercase();
    notice && !lower.contains("yyyy") && !lower.contains("[name") && !lower.contains("{name")
}
