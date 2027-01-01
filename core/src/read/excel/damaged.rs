use std::path::Path;

use super::central_headers::disagree_with_local_headers;
use super::{damaged_package, package_name};
use crate::{Detail, IqlebError, Ours};

const LIBRARY_TEXT: [&str; 15] = [
    "deflate stream",
    "Invalid checksum",
    "larger than its declared uncompressed size",
    "cannot decode input using UTF-8",
    "Xml error",
    "Xml attribute error",
    "Xlsx error: Worksheet",
    "Xlsx error: Unrecognized",
    "Parse float error",
    "ill-formed document",
    "file not found in archive",
    "invalid Zip archive",
    "invalid utf-8 sequence",
    "Zip error: InvalidArchive",
    "Zip error: Io(Error { kind: UnexpectedEof",
];

const OUR_SENTENCES: [&str; 5] = [
    "shared string index",
    "worksheet part",
    "sheet XML",
    "styles XML",
    "strings XML",
];

pub(super) fn is_operating_system_error(text: &str) -> bool {
    text.trim_end()
        .strip_suffix(')')
        .and_then(|rest| rest.rsplit_once("(os error "))
        .is_some_and(|(_, code)| code.parse::<i32>().is_ok())
}

fn is_library_damage(text: &str) -> bool {
    let outside_names: String = text.split('\'').step_by(2).collect();
    !is_operating_system_error(text)
        && !OUR_SENTENCES.iter().any(|sentence| text.contains(sentence))
        && LIBRARY_TEXT
            .iter()
            .any(|marker| outside_names.contains(marker))
}

pub(super) fn xml_error(error: impl Into<quick_xml::Error>) -> IqlebError {
    let error = error.into();
    let detail = match error {
        quick_xml::Error::Io(_) => Detail::foreign(error),
        _ => Detail::ours(Ours::ExcelUndecodable),
    };
    IqlebError::ReadFailed {
        path: String::new(),
        detail,
    }
}

fn is_damage_sentence(ours: &Ours) -> bool {
    matches!(ours, Ours::WorkbookDamaged { .. } | Ours::ExcelUndecodable)
}

pub(super) fn in_our_words(path: &Path, error: IqlebError) -> IqlebError {
    let invalid = |detail| IqlebError::InvalidData {
        path: path.display().to_string(),
        expected: Detail::name(package_name(path)),
        detail,
    };
    match error {
        IqlebError::ReadFailed {
            detail: Detail::Foreign(text),
            ..
        } if is_library_damage(&text) => invalid(Detail::ours(Ours::ExcelUndecodable)),
        IqlebError::ReadFailed {
            detail: Detail::Ours(ours),
            ..
        } if is_damage_sentence(&ours) => invalid(Detail::Ours(ours)),
        IqlebError::ReadFailed {
            detail: Detail::Foreign(ref text),
            ..
        } if !is_operating_system_error(text) && disagree_with_local_headers(path) => {
            damaged_package(path)
        }
        other => other,
    }
}
