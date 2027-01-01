use std::collections::HashMap;

use super::epoch::{read_styles, Styles};
use super::guard::bound_sheets;
use super::{open_compound, u16_at, workbook_chain, BufReader, Path, Source, Stream, BIFF8};
use crate::IqlebError;

#[cfg(test)]
pub(crate) static OPENS: std::sync::Mutex<Vec<std::path::PathBuf>> =
    std::sync::Mutex::new(Vec::new());

pub(in crate::read::excel) struct Index {
    chain: Vec<u64>,
    shift: u32,
    size: u64,
    pub(super) biff8: bool,
    starts: HashMap<String, u64>,
    pub(super) styles: Styles,
}

impl Index {
    pub(in crate::read::excel) fn open(path: &Path) -> Result<Option<Index>, IqlebError> {
        #[cfg(test)]
        OPENS
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(path.to_path_buf());
        Source::scan(path, Index::read)
    }

    fn read(file: &Source, length: u64) -> Option<Index> {
        let (compound, header) = open_compound(file, length)?;
        let (chain, shift, size) = workbook_chain(&compound, &header, length)?;
        let mut index = Index {
            chain,
            shift,
            size,
            biff8: false,
            starts: HashMap::new(),
            styles: Styles::default(),
        };
        let mut stream = index.stream(file);
        let mut head = [0; 6];
        stream.read(&mut head)?;
        let biff8 = u16_at(&head, 4)? == BIFF8;
        let styles = read_styles(&mut stream, biff8);
        let starts = bound_sheets(&mut stream).into_iter().collect();
        index.biff8 = biff8;
        index.styles = styles;
        index.starts = starts;
        Some(index)
    }

    fn stream<'a>(&'a self, file: &'a Source) -> Stream<'a> {
        Stream {
            reader: BufReader::with_capacity(1 << 16, file),
            chain: &self.chain,
            shift: self.shift,
            size: self.size,
            position: 0,
            at: None,
        }
    }

    pub(super) fn in_sheet<T>(
        &self,
        path: &Path,
        sheet: &str,
        body: impl FnOnce(&mut Stream<'_>, u64) -> Option<T>,
    ) -> Result<Option<T>, IqlebError> {
        let Some(start) = self.starts.get(sheet) else {
            return Ok(None);
        };
        Source::scan(path, |file, _| body(&mut self.stream(file), *start))
    }
}
