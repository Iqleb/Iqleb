use std::fs::File;
use std::path::{Path, PathBuf};

use super::refuse;
use crate::format::CodePage;
use crate::read::guard::{charged_read_exact, Budget};
use crate::{InputEncoding, IqlebError};

pub(super) const MAX_PRJ_BYTES: u64 = 64 * 1024;
const MAX_CPG_BYTES: u64 = 256;

pub(super) struct Siblings {
    pub(super) shx: PathBuf,
    pub(super) dbf: PathBuf,
    pub(super) prj: Option<PathBuf>,
    pub(super) cpg: Option<PathBuf>,
}

fn named(shp: &Path, extension: &str) -> PathBuf {
    shp.with_extension(extension)
}

fn same_name(shp: &Path) -> Vec<PathBuf> {
    let folder = match shp.parent() {
        Some(folder) if folder != Path::new("") => folder,
        _ => Path::new("."),
    };
    let mut files: Vec<PathBuf> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.file_name())
        .filter(|name| Path::new(name).file_stem() == shp.file_stem())
        .map(|name| shp.with_file_name(name))
        .filter(|path| path.is_file())
        .collect();
    files.sort();
    files
}

fn found(
    shp: &Path,
    files: &[PathBuf],
    extension: &str,
    what: &str,
) -> Result<Option<PathBuf>, IqlebError> {
    let mut matches = files.iter().filter(|path| {
        path.extension()
            .is_some_and(|found| found.eq_ignore_ascii_case(extension))
    });
    match (matches.next(), matches.next()) {
        (Some(first), Some(second)) => Err(refuse(
            shp,
            format!(
                "its {what} could be '{}' or '{}' beside it; keep only the one that belongs to it",
                file_name(first),
                file_name(second)
            ),
        )),
        (Some(only), None) => Ok(Some(only.clone())),
        _ => Ok([extension.to_owned(), extension.to_ascii_uppercase()]
            .iter()
            .map(|ext| named(shp, ext))
            .find(|candidate| candidate.is_file())),
    }
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn required(
    shp: &Path,
    files: &[PathBuf],
    extension: &str,
    what: &str,
) -> Result<PathBuf, IqlebError> {
    found(shp, files, extension, what)?.ok_or_else(|| {
        refuse(
            shp,
            format!(
                "its {what} must sit beside it as '{}', and that file is not there",
                file_name(&named(shp, extension))
            ),
        )
    })
}

pub(super) fn find(shp: &Path) -> Result<Siblings, IqlebError> {
    let files = same_name(shp);
    Ok(Siblings {
        shx: required(shp, &files, "shx", "index file")?,
        dbf: required(shp, &files, "dbf", "attribute table")?,
        prj: found(shp, &files, "prj", ".prj file")?,
        cpg: found(shp, &files, "cpg", ".cpg file")?,
    })
}

fn small_text(path: &Path, budget: &Budget, limit: u64, what: &str) -> Result<String, IqlebError> {
    let mut file = File::open(path).map_err(|e| IqlebError::io(path, e))?;
    let len = file.metadata().map_err(|e| IqlebError::io(path, e))?.len();
    if len > limit {
        return Err(refuse(
            path,
            format!("its {what} holds {len} bytes, above the {limit}-byte limit"),
        ));
    }
    let bytes = charged_read_exact(&mut file, budget, "a Shapefile sidecar", len)?;
    Ok(String::from_utf8_lossy(&bytes)
        .trim_matches(|c: char| c.is_whitespace() || c == '\0' || c == '\u{feff}')
        .to_owned())
}

pub(super) fn crs(prj: Option<&Path>, budget: &Budget) -> Result<String, IqlebError> {
    let Some(prj) = prj else {
        return Ok("undefined".to_owned());
    };
    let text = small_text(prj, budget, MAX_PRJ_BYTES, ".prj file")?;
    Ok(if text.is_empty() {
        "undefined".to_owned()
    } else {
        text
    })
}

pub(super) fn parse_code_page(raw: &str) -> Option<InputEncoding> {
    let lowered = raw.trim().to_ascii_lowercase();
    match lowered.as_str() {
        "utf-8" | "utf8" | "65001" => return Some(InputEncoding::Utf8),
        "iso-8859-1" | "iso8859-1" | "latin1" | "latin-1" | "28591" => {
            return Some(InputEncoding::Windows1252)
        }
        _ => {}
    }
    if let Some(encoding) = InputEncoding::parse(&lowered) {
        return Some(encoding);
    }
    let digits = lowered
        .trim_start_matches(|c: char| c.is_ascii_alphabetic() || matches!(c, ' ' | '-' | '_'));
    let number: u16 = digits.parse().ok()?;
    if number == 1252 {
        return Some(InputEncoding::Windows1252);
    }
    CodePage::ALL
        .into_iter()
        .find(|page| page.number() == number)
        .map(InputEncoding::CodePage)
}

pub(super) fn encoding(
    cpg: Option<&Path>,
    budget: &Budget,
) -> Result<Option<InputEncoding>, IqlebError> {
    let Some(cpg) = cpg else {
        return Ok(None);
    };
    let text = small_text(cpg, budget, MAX_CPG_BYTES, ".cpg file")?;
    if text.is_empty() {
        return Ok(None);
    }
    parse_code_page(&text).map(Some).ok_or_else(|| {
        refuse(
            cpg,
            format!(
                "its code page '{text}' is not one Iqleb maps to a text encoding; name the encoding with --input-encoding"
            ),
        )
    })
}
