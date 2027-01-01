use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use super::lexer::{is_ident, Source};

pub(super) struct TestInfo {
    pub(super) whole_file: bool,
    pub(super) ranges: Vec<(usize, usize)>,
    pub(super) modules: Vec<String>,
}

fn words(text: &str) -> Vec<&str> {
    text.split(|c: char| !is_ident(c))
        .filter(|w| !w.is_empty())
        .collect()
}

fn is_test_attribute(attr: &str) -> bool {
    let attr = attr.trim();
    if attr == "test" {
        return true;
    }
    let Some(rest) = attr.strip_prefix("cfg") else {
        return false;
    };
    let rest = rest.trim_start();
    rest.starts_with('(')
        && words(rest).contains(&"test")
        && !words(rest).contains(&"any")
        && !words(rest).contains(&"not")
}

pub(super) fn matching(mask: &[char], open_at: usize) -> Option<usize> {
    let mut depth = 0usize;
    for (k, &c) in mask.iter().enumerate().skip(open_at) {
        match c {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return Some(k);
                }
            }
            _ => {}
        }
    }
    None
}

pub(super) fn skip_ws(mask: &[char], mut i: usize) -> usize {
    while i < mask.len() && mask[i].is_whitespace() {
        i += 1;
    }
    i
}

pub(super) fn test_info(source: &Source) -> TestInfo {
    let mask = &source.mask;
    let mut info = TestInfo {
        whole_file: false,
        ranges: Vec::new(),
        modules: Vec::new(),
    };
    let mut i = 0;
    while i < mask.len() {
        if mask[i] != '#' {
            i += 1;
            continue;
        }
        let inner = mask.get(i + 1) == Some(&'!');
        let open = skip_ws(mask, i + 1 + usize::from(inner));
        if mask.get(open) != Some(&'[') {
            i += 1;
            continue;
        }
        let Some(close) = matching(mask, open) else {
            break;
        };
        let attr: String = mask[open + 1..close].iter().collect();
        i = close + 1;
        if !is_test_attribute(&attr) {
            continue;
        }
        if inner {
            info.whole_file = true;
            continue;
        }
        let mut at = skip_ws(mask, close + 1);
        while mask.get(at) == Some(&'#') {
            let o = skip_ws(mask, at + 1);
            match matching(mask, o) {
                Some(c) if mask.get(o) == Some(&'[') => at = skip_ws(mask, c + 1),
                _ => break,
            }
        }
        let mut end = at;
        while end < mask.len() {
            match mask[end] {
                ';' => break,
                '{' => {
                    end = matching(mask, end).unwrap_or(mask.len() - 1);
                    break;
                }
                '(' | '[' => end = matching(mask, end).unwrap_or(mask.len() - 1),
                _ => {}
            }
            end += 1;
        }
        let end = end.min(mask.len() - 1);
        let item: String = mask[at..=end].iter().collect();
        let item_words = words(&item);
        if let Some(pos) = item_words.iter().position(|w| *w == "mod") {
            if item.trim_end().ends_with(';') {
                if let Some(name) = item_words.get(pos + 1) {
                    info.modules.push((*name).to_string());
                }
            }
        }
        info.ranges.push((at, end));
    }
    info
}

pub(super) fn module_files(file: &Path, module: &str) -> (PathBuf, PathBuf) {
    let dir = file.parent().unwrap_or(Path::new(""));
    let stem = file.file_stem().and_then(|s| s.to_str()).unwrap_or("");
    let module_dir = if matches!(stem, "mod" | "lib" | "main") {
        dir.to_path_buf()
    } else {
        dir.join(stem)
    };
    (
        module_dir.join(format!("{module}.rs")),
        module_dir.join(module),
    )
}

pub(super) fn has_test_component(path: &Path) -> bool {
    path.components()
        .any(|c| matches!(c.as_os_str().to_str(), Some("tests") | Some("benches")))
}

pub(super) struct ExemptFiles {
    files: BTreeSet<PathBuf>,
    dirs: BTreeSet<PathBuf>,
}

impl ExemptFiles {
    pub(super) fn new() -> Self {
        Self {
            files: BTreeSet::new(),
            dirs: BTreeSet::new(),
        }
    }

    pub(super) fn add_modules(&mut self, file: &Path, modules: &[String]) {
        for module in modules {
            let (rs, dir) = module_files(file, module);
            self.files.insert(rs);
            self.dirs.insert(dir);
        }
    }

    pub(super) fn contains(&self, path: &Path) -> bool {
        has_test_component(path)
            || self.files.contains(path)
            || path.ancestors().skip(1).any(|a| self.dirs.contains(a))
    }
}
