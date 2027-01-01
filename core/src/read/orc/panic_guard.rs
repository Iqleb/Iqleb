use arrow::array::RecordBatch;
use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};

use super::errors::undecodable;
use crate::IqlebError;

pub(super) fn guarded<T>(
    path: &Path,
    f: impl FnOnce() -> Result<T, IqlebError>,
) -> Result<T, IqlebError> {
    match panic::catch_unwind(AssertUnwindSafe(|| {
        let _recovered = crate::panic_scope::enter();
        f()
    })) {
        Ok(result) => result,
        Err(_) => Err(undecodable(path)),
    }
}

pub(super) struct PanicGuarded<I> {
    pub(super) inner: Option<I>,
    pub(super) path: PathBuf,
}

impl<I> Iterator for PanicGuarded<I>
where
    I: Iterator<Item = Result<RecordBatch, IqlebError>>,
{
    type Item = Result<RecordBatch, IqlebError>;

    fn next(&mut self) -> Option<Self::Item> {
        let inner = self.inner.as_mut()?;
        let path = self.path.clone();
        match panic::catch_unwind(AssertUnwindSafe(|| {
            let _recovered = crate::panic_scope::enter();
            inner.next()
        })) {
            Ok(Some(item)) => Some(item),
            Ok(None) => {
                self.inner = None;
                None
            }
            Err(_) => {
                self.inner = None;
                Some(Err(undecodable(&path)))
            }
        }
    }
}
