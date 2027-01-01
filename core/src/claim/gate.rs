use std::fs::{File, OpenOptions, TryLockError};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const PATIENCE: Duration = Duration::from_secs(2);
const RETRY: Duration = Duration::from_millis(10);

pub struct SweepGate(Option<File>);

impl Drop for SweepGate {
    fn drop(&mut self) {
        if let Some(file) = &self.0 {
            let _ = file.unlock();
        }
    }
}

#[cfg(unix)]
fn gate_dir() -> io::Result<PathBuf> {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    let state = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| {
            std::env::home_dir()
                .filter(|home| home.is_absolute())
                .map(|home| home.join(".local/state"))
        })
        .ok_or(io::ErrorKind::NotFound)?;
    let dir = state.join("iqleb/gates");
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&dir)?;
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700))?;
    Ok(dir)
}

#[cfg(not(unix))]
fn gate_dir() -> io::Result<PathBuf> {
    Ok(std::env::temp_dir())
}

fn gate_file(dir: &Path) -> io::Result<File> {
    let hash = dir
        .to_string_lossy()
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        });
    let mut options = OpenOptions::new();
    options.read(true).write(true).create(true).truncate(false);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(gate_dir()?.join(format!(".iqleb-{hash:016x}.lock")))
}

pub fn lock_pending(dir: &Path) -> io::Result<Option<File>> {
    let Ok(file) = gate_file(dir) else {
        return Ok(None);
    };
    let deadline = Instant::now() + PATIENCE;
    loop {
        match file.try_lock_shared() {
            Ok(()) => return Ok(Some(file)),
            Err(TryLockError::Error(_)) => return Ok(None),
            Err(TryLockError::WouldBlock) if Instant::now() < deadline => {
                std::thread::sleep(RETRY);
            }
            Err(TryLockError::WouldBlock) => {
                return Err(io::Error::other(
                    "another Iqleb window is still tidying this folder; try again",
                ))
            }
        }
    }
}

impl SweepGate {
    pub fn enter(dir: &Path) -> Option<SweepGate> {
        match gate_file(dir) {
            Ok(file) => file.try_lock().ok().map(|()| SweepGate(Some(file))),
            Err(_) => Some(SweepGate(None)),
        }
    }
}

#[cfg(test)]
mod tests;
