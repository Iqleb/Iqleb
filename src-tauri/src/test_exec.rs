use std::io;
use std::process::{Child, Command, Output, Stdio};
use std::sync::{Mutex, MutexGuard, PoisonError};

static EXEC_FILES: Mutex<()> = Mutex::new(());

fn exec_files() -> MutexGuard<'static, ()> {
    EXEC_FILES.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) fn spawning<T>(spawn: impl FnOnce() -> T) -> T {
    let _spawning = exec_files();
    spawn()
}

#[cfg(target_os = "linux")]
pub(crate) fn write_executable(path: &std::path::Path, body: impl AsRef<[u8]>) {
    use std::os::unix::fs::PermissionsExt;
    let _writing = exec_files();
    std::fs::write(path, body).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

pub(crate) trait LockedSpawn {
    fn locked_spawn(&mut self) -> io::Result<Child>;
    fn locked_output(&mut self) -> io::Result<Output>;
}

impl LockedSpawn for Command {
    fn locked_spawn(&mut self) -> io::Result<Child> {
        spawning(|| self.spawn())
    }

    fn locked_output(&mut self) -> io::Result<Output> {
        self.stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .locked_spawn()?
            .wait_with_output()
    }
}
