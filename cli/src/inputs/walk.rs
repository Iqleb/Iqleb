use std::ffi::OsString;
use std::fs;
use std::path::{self, Component, Path, PathBuf};
use std::rc::Rc;

use glob::{MatchOptions, Pattern, PatternError};

pub(super) struct WalkLimit;

struct Part {
    pattern: Pattern,
    literal: String,
    wildcards: bool,
    recursive: bool,
}

struct Node {
    path: PathBuf,
    directory: bool,
    link: bool,
}

impl Node {
    fn from_path(path: PathBuf) -> Self {
        let directory = fs::metadata(&path).is_ok_and(|meta| meta.is_dir())
            && !super::source::is_bundle_dir(&path);
        let link = fs::symlink_metadata(&path).is_ok_and(|meta| meta.is_symlink());
        Self {
            path,
            directory,
            link,
        }
    }

    fn from_entry(path: PathBuf, entry: &fs::DirEntry) -> Self {
        let kind = entry.file_type().ok();
        let link = kind.is_some_and(|kind| kind.is_symlink());
        let is_dir = match kind {
            Some(kind) if !link => kind.is_dir(),
            _ => fs::metadata(&path).is_ok_and(|meta| meta.is_dir()),
        };
        let directory = is_dir && !super::source::is_bundle_dir(&path);
        Self {
            path,
            directory,
            link,
        }
    }
}

pub(super) struct Walk {
    parts: Rc<Vec<Part>>,
    require_dir: bool,
    options: MatchOptions,
    todo: Vec<(Node, usize)>,
    scope: Option<Node>,
    walked: usize,
    limit: usize,
    exceeded: bool,
}

impl Walk {
    pub(super) fn new(
        pattern: &str,
        case_sensitive: bool,
        limit: usize,
    ) -> Result<Self, PatternError> {
        Pattern::new(pattern)?;
        let mut components = Path::new(pattern).components().peekable();
        while matches!(
            components.peek(),
            Some(Component::Prefix(_) | Component::RootDir)
        ) {
            components.next();
        }
        let rest: PathBuf = components.map(|c| c.as_os_str()).collect();
        let normalized: PathBuf = Path::new(pattern).iter().collect();
        let root_len = normalized.as_os_str().len() - rest.as_os_str().len();
        let root = (root_len > 0).then(|| Path::new(&pattern[..root_len]));
        let options = MatchOptions {
            case_sensitive,
            ..MatchOptions::new()
        };
        let mut walk = Self {
            parts: Rc::new(Vec::new()),
            require_dir: pattern.ends_with(path::is_separator),
            options,
            todo: Vec::new(),
            scope: None,
            walked: 0,
            limit,
            exceeded: false,
        };
        if root.is_some_and(is_verbatim_but_not_disk) {
            return Ok(walk);
        }
        let mut parts = Vec::new();
        let texts = pattern[root_len..].split_terminator(path::is_separator);
        for text in texts {
            let literal = ["*", "?", "[", "]"]
                .iter()
                .fold(text.to_owned(), |text, sign| {
                    text.replace(&format!("[{sign}]"), sign)
                });
            let escaped = Pattern::escape(&literal) == text;
            parts.push(Part {
                pattern: Pattern::new(text)?,
                wildcards: !escaped && text.contains(['*', '?', '[']),
                literal,
                recursive: text == "**",
            });
        }
        walk.parts = Rc::new(parts);
        walk.scope = Some(Node::from_path(
            root.map_or_else(|| PathBuf::from("."), Path::to_path_buf),
        ));
        Ok(walk)
    }

    fn add(&mut self, idx: usize, next: Node) {
        if idx + 1 == self.parts.len() {
            self.todo.push((next, usize::MAX));
        } else {
            self.fill(idx + 1, &next);
        }
    }

    fn fill(&mut self, idx: usize, node: &Node) {
        let parts = Rc::clone(&self.parts);
        let part = &parts[idx];
        if !part.wildcards {
            let text = part.literal.as_str();
            let next = if node.path == Path::new(".") {
                PathBuf::from(text)
            } else {
                node.path.join(text)
            };
            self.add(idx, Node::from_path(next));
            return;
        }
        if !node.directory {
            return;
        }
        let current = node.path == Path::new(".");
        let children = fs::read_dir(&node.path).and_then(|entries| {
            entries
                .map(|entry| {
                    entry.map(|entry| {
                        let path = if current {
                            PathBuf::from(entry.file_name())
                        } else {
                            entry.path()
                        };
                        (Node::from_entry(path, &entry), entry.file_name())
                    })
                })
                .collect::<Result<Vec<(Node, OsString)>, _>>()
        });
        let Ok(mut children) = children else {
            return;
        };
        self.walked += children.len();
        if self.walked > self.limit {
            self.exceeded = true;
            return;
        }
        children.sort_by(|a, b| b.1.cmp(&a.1));
        self.todo
            .extend(children.into_iter().map(|(child, _)| (child, idx)));
        if part.pattern.as_str().starts_with('.') {
            for special in [".", ".."] {
                if part.pattern.matches_with(special, self.options) {
                    self.add(idx, Node::from_path(node.path.join(special)));
                }
            }
        }
    }
}

impl Iterator for Walk {
    type Item = Result<PathBuf, WalkLimit>;

    fn next(&mut self) -> Option<Self::Item> {
        if let Some(scope) = self.scope.take() {
            if !self.parts.is_empty() {
                self.fill(0, &scope);
            }
        }
        let last = self.parts.len().wrapping_sub(1);
        loop {
            if self.exceeded {
                self.exceeded = false;
                self.todo.clear();
                return Some(Err(WalkLimit));
            }
            if self.parts.is_empty() {
                return None;
            }
            let (node, mut idx) = self.todo.pop()?;
            if idx == usize::MAX {
                if self.require_dir && !node.directory {
                    continue;
                }
                return Some(Ok(node.path));
            }
            if self.parts[idx].recursive {
                let mut next = idx;
                while next < last && self.parts[next + 1].recursive {
                    next += 1;
                }
                if node.directory {
                    if !node.link {
                        self.fill(next, &node);
                    }
                    if next == last {
                        return Some(Ok(node.path));
                    }
                } else if next == last {
                    continue;
                }
                idx = next + 1;
            }
            let Some(name) = node.path.file_name().and_then(|s| s.to_str()) else {
                continue;
            };
            if self.parts[idx].pattern.matches_with(name, self.options) {
                if idx == last {
                    if !self.require_dir || node.directory {
                        return Some(Ok(node.path));
                    }
                } else {
                    self.fill(idx + 1, &node);
                }
            }
        }
    }
}

#[cfg(windows)]
fn is_verbatim_but_not_disk(root: &Path) -> bool {
    match root.components().next() {
        Some(Component::Prefix(prefix)) => {
            prefix.kind().is_verbatim() && !matches!(prefix.kind(), path::Prefix::VerbatimDisk(_))
        }
        _ => false,
    }
}

#[cfg(not(windows))]
fn is_verbatim_but_not_disk(_: &Path) -> bool {
    false
}
