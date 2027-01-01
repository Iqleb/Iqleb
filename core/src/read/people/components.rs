use std::collections::BTreeSet;
use std::io::BufRead;
use std::path::{Path, PathBuf};

use super::lines::{Lines, Property};
use crate::detail::Detail;
use crate::IqlebError;

pub(super) const MAX_COMPONENT_BYTES: usize = 8 * 1024 * 1024;

const MAX_DEPTH: usize = 8;

const MAX_HELD_BYTES: usize = 128 * 1024 * 1024;

const MAX_LEFT_OUT_NAME_BYTES: usize = 1024 * 1024;

fn held_bytes(property: &Property) -> usize {
    let params: usize = property
        .params
        .iter()
        .map(|(key, value)| size_of::<(String, String)>() + key.len() + value.len())
        .sum();
    size_of::<Property>()
        + property.name.len()
        + property.header.len()
        + property.value.len()
        + params
}

pub(super) struct Component {
    pub(super) props: Vec<Property>,
}

#[derive(Default)]
struct Size {
    bytes: usize,
    held: usize,
}

pub(super) struct Shape {
    pub(super) root: &'static str,
    pub(super) target_depth: usize,
    pub(super) wanted: &'static [&'static str],
    pub(super) reference: &'static [&'static str],
    pub(super) binary: &'static [&'static str],
    pub(super) keeps_nested: bool,
}

#[derive(Default)]
pub(super) struct LeftOut {
    pub(super) count: u64,
    pub(super) names: BTreeSet<String>,
}

pub(super) struct Components<R> {
    lines: Lines<R>,
    path: PathBuf,
    shape: Shape,
    stack: Vec<(String, usize)>,
    current: Option<(Component, Size)>,
    left_out_name_bytes: usize,
    seen_root: bool,
    pub(super) left_out: LeftOut,
}

impl<R: BufRead> Components<R> {
    pub(super) fn new(reader: R, path: &Path, shape: Shape) -> Self {
        Self {
            lines: Lines::new(reader, path, shape.binary),
            path: path.to_path_buf(),
            shape,
            stack: Vec::new(),
            current: None,
            left_out_name_bytes: 0,
            seen_root: false,
            left_out: LeftOut::default(),
        }
    }

    fn refuse(&self, detail: String) -> IqlebError {
        IqlebError::read_detail(&self.path, Detail::people_refused(detail))
    }

    fn keep(&mut self, property: Property) -> Result<(), IqlebError> {
        let Some((component, size)) = &mut self.current else {
            return Ok(());
        };
        size.bytes += property.header.len() + property.value.len();
        size.held += held_bytes(&property);
        if size.held > MAX_HELD_BYTES {
            return Err(self.refuse(format!(
                "the component ending near line {} holds more properties than fit in {} MiB, which Iqleb refuses",
                property.line,
                MAX_HELD_BYTES / (1024 * 1024)
            )));
        }
        if size.bytes > MAX_COMPONENT_BYTES {
            return Err(self.refuse(format!(
                "the component ending near line {} is larger than {} MiB, which Iqleb refuses",
                property.line,
                MAX_COMPONENT_BYTES / (1024 * 1024)
            )));
        }
        component.props.push(property);
        Ok(())
    }

    pub(super) fn next_component(
        &mut self,
        wanted: Option<&str>,
    ) -> Result<Option<Component>, IqlebError> {
        loop {
            let Some(property) = self.lines.next_property()? else {
                if let Some((open, line)) = self.stack.last() {
                    return Err(self.refuse(format!(
                        "the {open} component begun on line {line} is never closed with END:{open}"
                    )));
                }
                if !self.seen_root {
                    return Err(self.refuse(format!(
                        "it holds no BEGIN:{} component, so it is not a {} file",
                        self.shape.root,
                        self.shape.root.to_ascii_lowercase()
                    )));
                }
                return Ok(None);
            };
            match property.name.as_str() {
                "BEGIN" => {
                    let kind = property.value.trim().to_ascii_uppercase();
                    if self.stack.is_empty() {
                        if kind != self.shape.root {
                            return Err(self.refuse(format!(
                                "line {} begins {kind} where {} is expected",
                                property.line, self.shape.root
                            )));
                        }
                        self.seen_root = true;
                    }
                    if self.stack.len() >= MAX_DEPTH {
                        return Err(self.refuse(format!(
                            "line {} nests components more than {MAX_DEPTH} deep",
                            property.line
                        )));
                    }
                    let without_table = self.stack.len() + 1 == self.shape.target_depth
                        && !self.shape.wanted.contains(&kind.as_str())
                        && !self.shape.reference.contains(&kind.as_str());
                    if self.current.is_some() || without_table {
                        self.left_out.count += 1;
                        if self.left_out.names.insert(kind.clone()) {
                            self.left_out_name_bytes += size_of::<String>() + kind.len();
                        }
                        if self.left_out_name_bytes > MAX_LEFT_OUT_NAME_BYTES {
                            return Err(self.refuse(format!(
                                "the names of the parts left out by line {} are larger than {} MiB, which Iqleb refuses",
                                property.line,
                                MAX_LEFT_OUT_NAME_BYTES / (1024 * 1024)
                            )));
                        }
                    }
                    self.stack.push((kind.clone(), property.line));
                    let selected = wanted.is_none_or(|name| name == kind);
                    if self.current.is_none()
                        && self.stack.len() == self.shape.target_depth
                        && selected
                        && self.shape.wanted.contains(&kind.as_str())
                    {
                        self.current = Some((Component { props: Vec::new() }, Size::default()));
                    } else if self.shape.keeps_nested {
                        self.keep(property)?;
                    }
                }
                "END" => {
                    let kind = property.value.trim().to_ascii_uppercase();
                    match self.stack.pop() {
                        Some((open, _)) if open == kind => {}
                        Some((open, began)) => {
                            return Err(self.refuse(format!(
                                "line {} ends {kind}, but the {open} component begun on line {began} is still open",
                                property.line
                            )));
                        }
                        None => {
                            return Err(self.refuse(format!(
                                "line {} ends {kind}, which was never begun",
                                property.line
                            )));
                        }
                    }
                    if self.stack.len() + 1 == self.shape.target_depth {
                        if let Some((component, _)) = self.current.take() {
                            return Ok(Some(component));
                        }
                    } else if self.shape.keeps_nested {
                        self.keep(property)?;
                    }
                }
                _ => {
                    if self.stack.is_empty() {
                        return Err(self.refuse(format!(
                            "line {} is outside any BEGIN/END block",
                            property.line
                        )));
                    }
                    if self.stack.len() == self.shape.target_depth || self.shape.keeps_nested {
                        self.keep(property)?;
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
