use std::collections::HashSet;
use std::fs::File;
use std::io::BufReader;
use std::path::Path;

use zip::ZipArchive;

use super::super::guard::{human_bytes, Budget};
use super::xml::{self, Node};
use super::{check_not_blank, invalid, refused, MEMORY_FACTOR};
use crate::{InputFormat, IqlebError};

const MAX_LINK_DEPTH: usize = 8;

pub(super) fn read(
    path: &Path,
    file: File,
    ceiling: u64,
    budget: &Budget,
) -> Result<(Node, u64), IqlebError> {
    let zip = ZipArchive::new(BufReader::new(file)).map_err(|e| {
        invalid(
            path,
            InputFormat::Kmz,
            format!("the archive is not a readable ZIP: {e}"),
        )
    })?;
    let entries = zip
        .file_names_raw()
        .map(|name| loose(&String::from_utf8_lossy(name)))
        .collect();
    let mut archive = Archive {
        path,
        budget,
        zip,
        ceiling,
        expanded: 0,
        entries,
        read: HashSet::new(),
        skipped: HashSet::new(),
    };
    let main = archive.main_entry()?;
    let bytes = archive.bytes(&main)?;
    check_not_blank(path, &bytes)?;
    let mut root = archive.document(&main, &bytes, 0)?;
    archive.follow_links(&mut root, 1, &mut vec![main])?;
    let unlinked = archive.unlinked();
    Ok((root, unlinked))
}

struct Archive<'a> {
    path: &'a Path,
    budget: &'a Budget,
    zip: ZipArchive<BufReader<File>>,
    ceiling: u64,
    expanded: u64,
    entries: HashSet<String>,
    read: HashSet<usize>,
    skipped: HashSet<String>,
}

impl Archive<'_> {
    fn main_entry(&self) -> Result<String, IqlebError> {
        let names: Vec<_> = self.zip.file_names().filter_map(Result::ok).collect();
        names
            .iter()
            .find(|name| name.eq_ignore_ascii_case("doc.kml"))
            .or_else(|| names.iter().find(|name| is_kml(name)))
            .map(|name| name.to_string())
            .ok_or_else(|| self.refused("the archive holds no .kml file"))
    }

    fn bytes(&mut self, name: &str) -> Result<Vec<u8>, IqlebError> {
        let unreadable = |e: String| {
            invalid(
                self.path,
                InputFormat::Kmz,
                format!("the KML entry {name} cannot be read: {e}"),
            )
        };
        self.read.extend(self.zip.index_for_name(name));
        let mut entry = self
            .zip
            .by_name(name)
            .map_err(|e| unreadable(e.to_string()))?;
        let size = entry.size();
        self.expanded = self
            .expanded
            .saturating_add(size.max(entry.compressed_size()));
        if self.expanded > self.ceiling {
            return Err(IqlebError::DecompressionBomb {
                path: self.path.display().to_string(),
                expanded: human_bytes(self.expanded),
                limit: human_bytes(self.ceiling),
            });
        }
        let _charge = self.budget.reserve("KMZ entry", size)?;
        let mut bytes = Vec::new();
        std::io::copy(&mut entry, &mut bytes).map_err(|e| unreadable(e.to_string()))?;
        Ok(bytes)
    }

    fn document(&self, name: &str, bytes: &[u8], levels_above: usize) -> Result<Node, IqlebError> {
        self.budget.keep(
            "geodata document tree",
            (bytes.len() as u64).saturating_mul(MEMORY_FACTOR),
        )?;
        xml::parse_below(bytes, levels_above)
            .and_then(|root| xml::check_root(&root, "kml").map(|()| root))
            .map_err(|detail| self.refused(format!("{name}: {detail}")))
    }

    fn follow_links(
        &mut self,
        node: &mut Node,
        level: usize,
        open: &mut Vec<String>,
    ) -> Result<(), IqlebError> {
        for child in &mut node.children {
            match child.name.as_str() {
                "kml" | "Document" | "Folder" => self.follow_links(child, level + 1, open)?,
                "NetworkLink" => {
                    let Some(target) = self.target(child, &open[open.len() - 1]) else {
                        continue;
                    };
                    if open.contains(&target) {
                        return Err(self.refused(format!(
                            "the network link to {target} links back to itself"
                        )));
                    }
                    if open.len() > MAX_LINK_DEPTH {
                        return Err(self.refused(format!(
                            "network links nested deeper than {MAX_LINK_DEPTH} levels"
                        )));
                    }
                    let bytes = self.bytes(&target)?;
                    let mut linked = self.document(&target, &bytes, level + 1)?;
                    open.push(target);
                    self.follow_links(&mut linked, level + 2, open)?;
                    open.pop();
                    child.name = "kml".to_owned();
                    child.children.push(linked);
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn unlinked(&self) -> u64 {
        self.zip
            .file_names_raw()
            .enumerate()
            .filter(|(index, _)| !self.read.contains(index))
            .map(|(_, name)| loose(&String::from_utf8_lossy(name)))
            .filter(|name| is_kml(name) && !name.starts_with("__macosx/"))
            .filter(|name| !self.skipped.contains(name))
            .count() as u64
    }

    fn target(&mut self, link: &Node, holder: &str) -> Option<String> {
        let href = ["Link", "Url"]
            .iter()
            .find_map(|tag| link.child(tag)?.child_text("href"))?;
        let relative = !href.starts_with('/') && !href.contains([':', '\\', '?', '#']);
        let found = entry_name(href, holder).filter(|name| {
            relative && is_kml(name) && self.zip.index_for_name_raw(name.as_bytes()).is_some()
        });
        if found.is_none() {
            let path = href.split(['?', '#']).next()?;
            let name = entry_name(&loose(path), &loose(holder));
            self.skipped
                .extend(name.filter(|name| self.entries.contains(name)));
        }
        found
    }

    fn refused(&self, detail: impl ToString) -> IqlebError {
        refused(self.path, InputFormat::Kmz, detail)
    }
}

fn entry_name(href: &str, holder: &str) -> Option<String> {
    let mut parts: Vec<&str> = holder.split('/').collect();
    parts.pop();
    for part in href.split('/') {
        match part {
            "." => {}
            ".." => {
                parts.pop()?;
            }
            _ => parts.push(part),
        }
    }
    Some(parts.join("/"))
}

fn loose(name: &str) -> String {
    percent_decoded(name).replace('\\', "/").to_lowercase()
}

fn percent_decoded(text: &str) -> String {
    let mut pieces = text.split('%');
    let mut bytes = pieces.next().unwrap_or_default().as_bytes().to_vec();
    for piece in pieces {
        match piece.get(..2).map(|hex| u8::from_str_radix(hex, 16)) {
            Some(Ok(byte)) => {
                bytes.push(byte);
                bytes.extend_from_slice(&piece.as_bytes()[2..]);
            }
            _ => {
                bytes.push(b'%');
                bytes.extend_from_slice(piece.as_bytes());
            }
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

fn is_kml(name: &str) -> bool {
    name.to_ascii_lowercase().ends_with(".kml")
}
