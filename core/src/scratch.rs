use std::fs::File;
use std::io;

pub(crate) const ATTEMPTS: usize = 4;

pub(crate) fn file() -> io::Result<File> {
    retrying(denied, tempfile::tempfile)
}

pub(crate) fn denied(error: &io::Error) -> bool {
    error.kind() == io::ErrorKind::PermissionDenied
}

pub(crate) fn retrying<T, E>(
    transient: impl Fn(&E) -> bool,
    mut create: impl FnMut() -> Result<T, E>,
) -> Result<T, E> {
    for _ in 1..ATTEMPTS {
        match create() {
            Err(error) if transient(&error) => {}
            outcome => return outcome,
        }
    }
    create()
}
