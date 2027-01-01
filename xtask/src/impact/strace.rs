use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};

use super::map::Read;

pub(super) const CALLS: &str =
    "trace=open,openat,execve,stat,lstat,newfstatat,statx,readlink,access,faccessat2";
const TOOLS_THAT_READ: &[&str] = &["git", "cargo", "node", "rustc"];
const UNTRACKED: &[&str] = &["target", ".git", "node_modules"];

#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Observed {
    pub(super) reads: BTreeSet<Read>,
    pub(super) own_programs: usize,
    pub(super) runs_a_tool: bool,
}

pub(super) fn observed(log: &str, root: &Path, folder: &Path) -> Observed {
    let mut seen = Observed::default();
    for line in log.lines() {
        let Some(name) = line.split('"').nth(1) else {
            continue;
        };
        if line.contains("execve(") {
            if !line.contains("= -1 ") {
                let program = name.rsplit('/').next().unwrap_or(name);
                seen.runs_a_tool |= TOOLS_THAT_READ.contains(&program);
                seen.own_programs += usize::from(Path::new(name).starts_with(root));
            }
            continue;
        }
        let Some(path) = inside(&folder.join(name), root) else {
            continue;
        };
        seen.reads.insert(if line.contains("ENOENT") {
            Read::Missing(path)
        } else if line.contains("O_DIRECTORY") {
            Read::Listing(path)
        } else {
            Read::File(path)
        });
    }
    seen
}

pub(super) fn inside(path: &Path, root: &Path) -> Option<String> {
    let mut clean = PathBuf::new();
    for part in path.components() {
        match part {
            Component::ParentDir => {
                clean.pop();
            }
            Component::CurDir => {}
            part => clean.push(part),
        }
    }
    let parts: Vec<&str> = clean
        .strip_prefix(root)
        .ok()?
        .iter()
        .map(|part| part.to_str())
        .collect::<Option<_>>()?;
    (!UNTRACKED.contains(parts.first()?)).then(|| parts.join("/"))
}
