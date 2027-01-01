use std::io::{BufRead, BufReader};
use std::path::Path;

use quick_xml::events::Event;
use quick_xml::Reader;

use super::super::dimensions::{checked_workbook_part, related_parts, resolve_part};
use crate::document_security::{depth_error, MAX_STRUCTURAL_DEPTH};
use crate::shared_archive::Archive;
use crate::{Detail, IqlebError};

pub(super) struct ElementDepth {
    part: String,
    depth: usize,
}

impl ElementDepth {
    pub(super) fn new(part: &str) -> Self {
        Self {
            part: part.to_owned(),
            depth: 0,
        }
    }

    pub(super) fn open(&mut self) -> Result<(), IqlebError> {
        self.depth += 1;
        if self.depth > MAX_STRUCTURAL_DEPTH {
            return Err(self.refusal(0));
        }
        Ok(())
    }

    pub(super) fn remaining(&self) -> usize {
        MAX_STRUCTURAL_DEPTH - self.depth
    }

    pub(super) fn refusal(&self, nested: usize) -> IqlebError {
        IqlebError::ReadFailed {
            path: String::new(),
            detail: Detail::workbook_over_limit(
                depth_error(&self.part, self.depth + nested, MAX_STRUCTURAL_DEPTH).detail(),
            ),
        }
    }

    pub(super) fn close(&mut self) {
        self.depth -= 1;
    }
}

pub(super) fn at_path(error: IqlebError, path: &Path) -> IqlebError {
    match error {
        IqlebError::ReadFailed { detail, .. } => IqlebError::ReadFailed {
            path: path.display().to_string(),
            detail,
        },
        other => other,
    }
}

const DEFAULT_WORKBOOK_PART: &str = "xl/workbook.xml";

pub(super) fn check_package_depths(path: &Path) -> Result<(), IqlebError> {
    let Ok(mut archive) = crate::shared_archive::open(path) else {
        return Ok(());
    };
    for part in [
        "[Content_Types].xml",
        "_rels/.rels",
        "content.xml",
        "META-INF/manifest.xml",
    ] {
        check_part(&mut archive, path, part)?;
    }
    let workbook =
        checked_workbook_part(&mut archive).unwrap_or_else(|_| DEFAULT_WORKBOOK_PART.into());
    let (dir, file) = workbook.rsplit_once('/').unwrap_or(("", workbook.as_str()));
    let workbook_rels = if dir.is_empty() {
        format!("_rels/{file}.rels")
    } else {
        format!("{dir}/_rels/{file}.rels")
    };
    for part in [workbook.as_str(), workbook_rels.as_str()] {
        check_part(&mut archive, path, part)?;
    }
    if let Ok(related) = related_parts(&mut archive) {
        for part in [related.strings.as_str(), related.styles.as_str()] {
            check_part(&mut archive, path, part)?;
        }
    }
    Ok(())
}

pub(super) fn check_all_parts(path: &Path) -> Result<(), IqlebError> {
    let Ok(mut archive) = crate::shared_archive::open(path) else {
        return Ok(());
    };
    let names: Vec<String> = archive
        .file_names()
        .filter_map(|name| name.ok().map(|name| name.into_owned()))
        .filter(|name| {
            let lower = name.to_ascii_lowercase();
            lower.ends_with(".xml") || lower.ends_with(".rels")
        })
        .collect();
    for name in names {
        check_part(&mut archive, path, &name)?;
    }
    Ok(())
}

fn check_part(archive: &mut Archive, path: &Path, part: &str) -> Result<(), IqlebError> {
    let Ok(entry) = archive.by_name(&resolve_part(archive, part)) else {
        return Ok(());
    };
    let mut reader = Reader::from_reader(BufReader::new(entry));
    let mut depth = ElementDepth::new(part);
    let mut buf = Vec::new();
    loop {
        buf.clear();
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(_)) => depth.open().map_err(|error| at_path(error, path))?,
            Ok(Event::End(_)) => depth.close(),
            Ok(Event::Text(_)) => continue,
            Ok(Event::Eof) | Err(_) => return Ok(()),
            Ok(_) => {}
        }
        if skip_text(reader.get_mut()).is_err() {
            return Ok(());
        }
    }
}

pub(super) fn skip_text(source: &mut impl BufRead) -> std::io::Result<()> {
    loop {
        let available = source.fill_buf()?;
        if available.is_empty() {
            return Ok(());
        }
        let text = available
            .iter()
            .position(|&byte| byte == b'<')
            .unwrap_or(available.len());
        let markup = text < available.len();
        source.consume(text);
        if markup {
            return Ok(());
        }
    }
}
