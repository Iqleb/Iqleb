#[cfg(unix)]
#[allow(unsafe_code)]
pub fn keep_ignored_hangup<E>(install_handlers: impl FnOnce() -> Result<(), E>) -> Result<(), E> {
    extern "C" {
        fn signal(signal: i32, handler: usize) -> usize;
    }
    const SIGHUP: i32 = 1;
    const SIG_IGN: usize = 1;
    let inherited = unsafe { signal(SIGHUP, SIG_IGN) };
    let installed = install_handlers();
    if inherited == SIG_IGN || installed.is_err() {
        unsafe { signal(SIGHUP, inherited) };
    }
    installed
}

#[cfg(not(unix))]
pub fn keep_ignored_hangup<E>(install_handlers: impl FnOnce() -> Result<(), E>) -> Result<(), E> {
    install_handlers()
}
