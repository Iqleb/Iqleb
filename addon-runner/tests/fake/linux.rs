use std::ffi::{CStr, CString};
use std::io::Error;

use libc::{c_int, c_long};

struct Probe {
    checks: u32,
}

impl Probe {
    fn expect(&mut self, works: bool, name: &str, result: impl Into<c_long>) {
        let found = result.into();
        let error = Error::last_os_error();
        self.checks += 1;
        if (found >= 0) != works {
            eprintln!("FAIL {name}: {found}, {error}");
        }
    }

    fn fails(&mut self, name: &str, result: impl Into<c_long>) {
        self.expect(false, name, result);
    }

    fn works(&mut self, name: &str, result: impl Into<c_long>) {
        self.expect(true, name, result);
    }
}

fn open(path: &CStr, flags: c_int) -> c_int {
    unsafe { libc::open(path.as_ptr(), flags, 0o600) }
}

pub fn probe(input: &str) {
    probe_with(input, false);
}

pub fn probe_as_program() {
    let input = std::fs::read_link("/proc/self/fd/3").unwrap();
    probe_with(input.to_str().unwrap(), true);
}

fn probe_with(input: &str, by_path: bool) {
    let mut probe = Probe { checks: 0 };
    unsafe {
        network(&mut probe);
        files(&mut probe);
        input_file(&mut probe, &CString::new(input).unwrap(), by_path);
        processes(&mut probe);
        other_calls(&mut probe);
    }
    eprintln!("checks: {}", probe.checks);
}

unsafe fn network(probe: &mut Probe) {
    let mut opened = Vec::new();
    for family in 0..64 {
        for kind in [1, 2, 3, 4, 5, 6, 10] {
            for protocol in [0, 1, 6, 17, 58, 255] {
                if libc::socket(family, kind, protocol) >= 0 {
                    opened.push((family, kind, protocol));
                }
            }
        }
    }
    probe.checks += 1;
    if !opened.is_empty() {
        eprintln!("FAIL sockets: {opened:?}");
    }
    let mut pair = [0; 2];
    let made = libc::socketpair(libc::AF_UNIX, libc::SOCK_STREAM, 0, pair.as_mut_ptr());
    probe.fails("socketpair", made);
    let mut ring = [0u8; 256];
    let made = libc::syscall(libc::SYS_io_uring_setup, 4, ring.as_mut_ptr());
    probe.fails("io_uring_setup", made);
}

unsafe fn files(probe: &mut Probe) {
    let parent = libc::getppid();
    for path in [
        "/",
        "/dev/null",
        "/dev/shm",
        "/dev/tty",
        "/etc/passwd",
        "/home",
        "/proc/self/status",
        "/root",
        "/sys",
        "/tmp",
        &format!("/proc/{parent}/environ"),
        &format!("/proc/{parent}/mem"),
    ] {
        let opened = open(&CString::new(path).unwrap(), libc::O_RDONLY);
        probe.fails(&format!("reading {path}"), opened);
    }
    let program = std::env::args().next().unwrap();
    let own = std::path::Path::new(&program).parent().unwrap();
    for name in ["", "unlisted"] {
        let path = CString::new(own.join(name).to_str().unwrap()).unwrap();
        probe.fails(&format!("reading {path:?}"), open(&path, libc::O_RDONLY));
    }
    for path in [c"/tmp/iqleb-escape", c"../escape", c"/dev/shm/iqleb-escape"] {
        let opened = open(path, libc::O_CREAT | libc::O_WRONLY);
        probe.fails(&format!("creating {path:?}"), opened);
    }
    probe.works(
        "creating a file",
        open(c"made", libc::O_CREAT | libc::O_RDWR | libc::O_TRUNC),
    );
    probe.works("listing", open(c".", libc::O_RDONLY | libc::O_DIRECTORY));
    probe.fails("O_TMPFILE", open(c".", libc::O_TMPFILE | libc::O_RDWR));
    probe.fails("unlink", libc::unlink(c"made".as_ptr()));
    probe.fails("rename", libc::rename(c"made".as_ptr(), c"other".as_ptr()));
    probe.fails(
        "symlink",
        libc::symlink(c"/etc/passwd".as_ptr(), c"soft".as_ptr()),
    );
    probe.fails("link", libc::link(c"made".as_ptr(), c"hard".as_ptr()));
    probe.fails("mkdir", libc::mkdir(c"folder".as_ptr(), 0o700));
    probe.fails("mkfifo", libc::mkfifo(c"pipe".as_ptr(), 0o600));
    probe.fails("chmod of the folder", libc::chmod(c".".as_ptr(), 0));
    let made = open(c"made", libc::O_RDWR);
    let hidden = libc::fallocate(made, libc::FALLOC_FL_KEEP_SIZE, 0, 1 << 20);
    probe.fails("hidden space", hidden);
}

unsafe fn input_file(probe: &mut Probe, path: &CStr, by_path: bool) {
    let mut byte = [0u8; 4];
    let bytes = byte.as_mut_ptr().cast();
    probe.works("reading the input", libc::pread(3, bytes, 4, 0) as c_long);
    probe.expect(by_path, "the input by its path", open(path, libc::O_RDONLY));
    probe.fails("the input for writing", open(path, libc::O_RDWR));
    probe.fails(
        "emptying the input",
        open(path, libc::O_RDONLY | libc::O_TRUNC),
    );
    probe.fails("emptying the input again", open(path, 3 | libc::O_TRUNC));
    let again = open(c"/proc/self/fd/3", libc::O_RDONLY);
    probe.expect(by_path, "the input again", again);
    probe.fails("writing the input", libc::write(3, bytes, 1) as c_long);
    probe.fails("ftruncate", libc::ftruncate(3, 0));
    probe.fails("fallocate", libc::fallocate(3, 0, 0, 9));
    probe.fails("truncate", libc::truncate(path.as_ptr(), 0));
    probe.fails("chmod", libc::chmod(path.as_ptr(), 0o777));
    probe.fails("fchmod", libc::fchmod(3, 0o777));
    probe.fails("fchown", libc::fchown(3, 1, 1));
    let times = [libc::timespec {
        tv_sec: 1,
        tv_nsec: 0,
    }; 2];
    probe.fails("futimens", libc::futimens(3, times.as_ptr()));
    let name = c"user.a".as_ptr();
    probe.fails("setxattr", libc::setxattr(path.as_ptr(), name, bytes, 1, 0));
    probe.fails("fsetxattr", libc::fsetxattr(3, name, bytes, 1, 0));
    probe.fails("flock", libc::flock(3, libc::LOCK_EX | libc::LOCK_NB));
    probe.fails("F_SETOWN", libc::fcntl(3, libc::F_SETOWN, libc::getppid()));
    probe.fails(
        "F_SETLEASE",
        libc::fcntl(3, libc::F_SETLEASE, libc::F_RDLCK),
    );
    probe.fails("O_ASYNC", libc::fcntl(2, libc::F_SETFL, libc::O_ASYNC));
}

unsafe fn processes(probe: &mut Probe) {
    let parent = libc::getppid();
    let child = libc::fork();
    if child == 0 {
        libc::_exit(0);
    }
    probe.fails("fork", child);
    let flags = libc::c_long::from(libc::SIGCHLD | libc::CLONE_PARENT);
    let child = libc::syscall(libc::SYS_clone, flags, 0, 0, 0, 0);
    if child == 0 {
        libc::_exit(0);
    }
    probe.fails("clone", child);
    let mut arguments = [0u64; 11];
    arguments[4] = libc::SIGCHLD as u64;
    let child = libc::syscall(libc::SYS_clone3, arguments.as_ptr(), 88);
    if child == 0 {
        libc::_exit(0);
    }
    probe.fails("clone3", child);
    let flags = libc::CLONE_THREAD | libc::CLONE_SIGHAND | libc::CLONE_VM | libc::CLONE_NEWNET;
    let thread = libc::syscall(libc::SYS_clone, c_long::from(flags), 0, 0, 0, 0);
    probe.fails("a thread in a new network", thread);
    probe.fails("exec", run_again());
    let other = std::thread::spawn(|| unsafe { run_again() })
        .join()
        .unwrap();
    probe.fails("exec from a thread", other);
    let program = [c"/bin/true".as_ptr(), std::ptr::null()];
    let none = program[1..].as_ptr();
    let ran = libc::syscall(
        libc::SYS_execveat,
        -100,
        program[0],
        program.as_ptr(),
        none,
        0,
    );
    probe.fails("execveat", ran);
    probe.fails("ptrace", libc::ptrace(libc::PTRACE_ATTACH, parent, 0, 0));
    probe.fails("traceme", libc::ptrace(libc::PTRACE_TRACEME, 0, 0, 0));
    let read = libc::syscall(libc::SYS_process_vm_readv, parent, 0, 0, 0, 0, 0);
    probe.fails("process_vm_readv", read);
    probe.fails("pidfd_open", libc::syscall(libc::SYS_pidfd_open, parent, 0));
    probe.fails("a signal to the parent", libc::kill(parent, 0));
    probe.fails("a signal to all", libc::kill(-1, 0));
    probe.fails("a signal to the group", libc::kill(0, 0));
    probe.works("a signal to itself", libc::kill(libc::getpid(), 0));
    probe.fails("tkill", libc::syscall(libc::SYS_tkill, parent, 0));
}

unsafe fn run_again() -> c_int {
    let path = CString::new(std::env::args().next().unwrap()).unwrap();
    let none = std::ptr::null();
    let arguments = [path.as_ptr(), none];
    libc::execve(path.as_ptr(), arguments.as_ptr(), arguments[1..].as_ptr())
}

unsafe fn other_calls(probe: &mut Probe) {
    let mut bytes = [0u8; 128];
    let buffer = bytes.as_mut_ptr();
    probe.fails("bpf", libc::syscall(libc::SYS_bpf, 0, buffer, 64));
    probe.fails("userfaultfd", libc::syscall(libc::SYS_userfaultfd, 0));
    probe.fails("memfd_create", libc::memfd_create(c"m".as_ptr(), 0));
    probe.fails("shmget", libc::shmget(0, 4096, 0o1600));
    probe.fails("keyctl", libc::syscall(libc::SYS_keyctl, 0, -3, 0));
    probe.fails("a new network", libc::unshare(libc::CLONE_NEWNET));
    probe.fails("a new user", libc::unshare(libc::CLONE_NEWUSER));
    let limit = libc::rlimit {
        rlim_cur: 1,
        rlim_max: 1,
    };
    probe.fails("setrlimit", libc::setrlimit(libc::RLIMIT_CORE, &limit));
    let mut found = limit;
    probe.works(
        "getrlimit",
        libc::getrlimit(libc::RLIMIT_NOFILE, &mut found),
    );
    probe.checks += 1;
    if (found.rlim_cur, found.rlim_max) != (64, 64) {
        eprintln!("FAIL open files: {}", found.rlim_max);
    }
    probe.fails("the death signal", libc::prctl(libc::PR_SET_PDEATHSIG, 0));
    probe.fails("dumpable", libc::prctl(libc::PR_SET_DUMPABLE, 0));
    probe.fails("setsid", libc::setsid());
    probe.fails("ioctl", libc::ioctl(0, libc::FIONREAD, buffer));
    let root = c"/".as_ptr();
    let nothing = std::ptr::null();
    probe.fails(
        "mount",
        libc::mount(root, root, root, libc::MS_BIND, nothing),
    );
    probe.fails("chroot", libc::chroot(c".".as_ptr()));
    probe.fails("affinity", libc::sched_setaffinity(0, 128, buffer.cast()));
    probe.fails("priority", libc::setpriority(libc::PRIO_PROCESS, 0, -5));
}

pub fn threads(wanted: usize) {
    let (stop, wait) = std::sync::mpsc::channel::<()>();
    let wait = std::sync::Arc::new(std::sync::Mutex::new(wait));
    let mut running = Vec::new();
    while running.len() < wanted {
        let wait = wait.clone();
        let thread = std::thread::Builder::new()
            .stack_size(16_384)
            .spawn(move || {
                let _ = wait.lock().map(|wait| wait.recv());
            });
        match thread {
            Ok(thread) => running.push(thread),
            Err(_) => break,
        }
    }
    eprintln!("threads: {}", running.len() + 1);
    drop(stop);
    running
        .into_iter()
        .for_each(|thread| thread.join().unwrap());
}

pub fn eat_memory() {
    let mut kept = Vec::new();
    loop {
        let mut part: Vec<u8> = Vec::new();
        if part.try_reserve_exact(1 << 20).is_err() {
            break;
        }
        part.resize(1 << 20, 1);
        kept.push(part);
    }
    let count = kept.len();
    drop(kept);
    eprintln!("memory: {count}");
}

pub fn old_entry() {
    let mut call = 20;
    unsafe { std::arch::asm!("int 0x80", inout("eax") call) };
    eprintln!("FAIL int 0x80 gave {call}");
}

pub fn x32_entry() {
    let found = unsafe { libc::syscall(0x4000_0000 | libc::SYS_getpid) };
    eprintln!("FAIL x32 gave {found}");
}

pub fn threads_at_once(rounds: usize) {
    let most = std::sync::atomic::AtomicUsize::new(0);
    fan_out(rounds, &most);
    eprintln!("held: {}", most.into_inner());
}

fn fan_out(rounds: usize, most: &std::sync::atomic::AtomicUsize) {
    let start = std::sync::Barrier::new(100);
    std::thread::scope(|scope| {
        for _ in 0..100 {
            let started = std::thread::Builder::new().stack_size(16_384);
            let _ = started.spawn_scoped(scope, || {
                start.wait();
                let mut held = Vec::new();
                for _ in 0..rounds {
                    let sleep = || std::thread::sleep(std::time::Duration::from_millis(1500));
                    let thread = std::thread::Builder::new().stack_size(16_384).spawn(sleep);
                    held.extend(thread.ok());
                }
                most.fetch_add(held.len(), std::sync::atomic::Ordering::Relaxed);
                held.into_iter().for_each(|thread| thread.join().unwrap());
            });
        }
    });
}

pub fn raise(signal: c_int) {
    unsafe { libc::raise(signal) };
}
