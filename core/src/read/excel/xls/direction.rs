use super::guard::walk;
use super::index::Index;
use super::{u16_at, Path};
use crate::IqlebError;

const WINDOW2: u16 = 0x023E;
const RIGHT_TO_LEFT: u16 = 0x0040;

pub(in crate::read::excel) fn right_to_left(
    path: &Path,
    sheet: &str,
    index: &Index,
) -> Result<bool, IqlebError> {
    let mut found = false;
    index.in_sheet(path, sheet, |stream, start| {
        walk(stream, start, |stream, kind, length| {
            if kind != WINDOW2 || length < 2 {
                return Some(());
            }
            let mut flags = [0; 2];
            stream.read(&mut flags)?;
            found = u16_at(&flags, 0)? & RIGHT_TO_LEFT != 0;
            None
        });
        Some(())
    })?;
    Ok(found)
}
