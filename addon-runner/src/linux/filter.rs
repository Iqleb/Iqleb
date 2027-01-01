use libc::sock_filter;

const LOAD: u16 = 0x20;
const AND: u16 = 0x54;
const EQUAL: u16 = 0x15;
const AT_LEAST: u16 = 0x35;
const ANY_BIT: u16 = 0x45;
const RETURN: u16 = 0x06;

const ALLOW: u32 = 0x7fff_0000;
const ASK: u32 = 0x7fc0_0000;
const KILL: u32 = 0x8000_0000;
const MISSING: u32 = 0x0005_0000 | libc::ENOSYS as u32;

const X86_64: u32 = 0xc000_003e;
const X32: u32 = 0x4000_0000;
const NUMBER: u32 = 0;
const ARCHITECTURE: u32 = 4;

const FREE: [libc::c_long; 82] = [
    libc::SYS_access,
    libc::SYS_arch_prctl,
    libc::SYS_brk,
    libc::SYS_clock_getres,
    libc::SYS_clock_gettime,
    libc::SYS_clock_nanosleep,
    libc::SYS_close,
    libc::SYS_close_range,
    libc::SYS_copy_file_range,
    libc::SYS_dup,
    libc::SYS_dup2,
    libc::SYS_dup3,
    libc::SYS_epoll_create1,
    libc::SYS_epoll_ctl,
    libc::SYS_epoll_pwait,
    libc::SYS_epoll_wait,
    libc::SYS_eventfd2,
    libc::SYS_execve,
    libc::SYS_exit,
    libc::SYS_exit_group,
    libc::SYS_faccessat,
    libc::SYS_faccessat2,
    libc::SYS_fadvise64,
    libc::SYS_fdatasync,
    libc::SYS_fstat,
    libc::SYS_fsync,
    libc::SYS_ftruncate,
    libc::SYS_futex,
    libc::SYS_getcwd,
    libc::SYS_getdents64,
    libc::SYS_getegid,
    libc::SYS_geteuid,
    libc::SYS_getgid,
    libc::SYS_getpid,
    libc::SYS_getppid,
    libc::SYS_getrandom,
    libc::SYS_getrusage,
    libc::SYS_gettid,
    libc::SYS_gettimeofday,
    libc::SYS_getuid,
    libc::SYS_lseek,
    libc::SYS_lstat,
    libc::SYS_madvise,
    libc::SYS_membarrier,
    libc::SYS_mmap,
    libc::SYS_mprotect,
    libc::SYS_mremap,
    libc::SYS_munmap,
    libc::SYS_nanosleep,
    libc::SYS_newfstatat,
    libc::SYS_pipe,
    libc::SYS_pipe2,
    libc::SYS_poll,
    libc::SYS_ppoll,
    libc::SYS_pread64,
    libc::SYS_preadv,
    libc::SYS_pselect6,
    libc::SYS_pwrite64,
    libc::SYS_pwritev,
    libc::SYS_read,
    libc::SYS_readlink,
    libc::SYS_readlinkat,
    libc::SYS_readv,
    libc::SYS_restart_syscall,
    libc::SYS_rseq,
    libc::SYS_rt_sigaction,
    libc::SYS_rt_sigprocmask,
    libc::SYS_rt_sigreturn,
    libc::SYS_sched_getaffinity,
    libc::SYS_sched_yield,
    libc::SYS_select,
    libc::SYS_sendfile,
    libc::SYS_set_robust_list,
    libc::SYS_set_tid_address,
    libc::SYS_sigaltstack,
    libc::SYS_stat,
    libc::SYS_statx,
    libc::SYS_sysinfo,
    libc::SYS_time,
    libc::SYS_times,
    libc::SYS_write,
    libc::SYS_writev,
];

const DUPLICATE_AND_FLAGS: [libc::c_int; 5] = [
    libc::F_DUPFD,
    libc::F_DUPFD_CLOEXEC,
    libc::F_GETFD,
    libc::F_SETFD,
    libc::F_GETFL,
];

const THREAD: libc::c_int =
    libc::CLONE_THREAD | libc::CLONE_FILES | libc::CLONE_FS | libc::CLONE_VM;
const NOT_FOR_A_THREAD: libc::c_int = libc::CLONE_NEWNS
    | libc::CLONE_NEWCGROUP
    | libc::CLONE_NEWUTS
    | libc::CLONE_NEWIPC
    | libc::CLONE_NEWUSER
    | libc::CLONE_NEWPID
    | libc::CLONE_NEWNET
    | libc::CLONE_UNTRACED
    | libc::CLONE_PTRACE;

pub(super) struct Filter {
    pub(super) program: Vec<sock_filter>,
    own_process: Vec<usize>,
}

fn step(code: u16, k: u32) -> sock_filter {
    jump(code, k, 0, 0)
}

fn jump(code: u16, k: u32, jt: u8, jf: u8) -> sock_filter {
    sock_filter { code, jt, jf, k }
}

fn argument(index: u32) -> sock_filter {
    step(LOAD, 16 + 8 * index)
}

fn argument_high(index: u32) -> sock_filter {
    step(LOAD, 20 + 8 * index)
}

pub(super) fn asking() -> Vec<sock_filter> {
    vec![
        step(LOAD, NUMBER),
        jump(EQUAL, libc::SYS_execve as u32, 1, 0),
        jump(EQUAL, libc::SYS_clone as u32, 0, 1),
        step(RETURN, ASK),
        step(RETURN, ALLOW),
    ]
}

impl Filter {
    pub(super) fn new() -> Self {
        let mut filter = Filter {
            program: vec![
                step(LOAD, ARCHITECTURE),
                jump(EQUAL, X86_64, 1, 0),
                step(RETURN, KILL),
                step(LOAD, NUMBER),
                jump(AT_LEAST, X32, 0, 1),
                step(RETURN, KILL),
            ],
            own_process: Vec::new(),
        };
        for call in FREE {
            filter.when(call, &[step(RETURN, ALLOW)]);
        }
        for (call, flags) in [(libc::SYS_open, 1), (libc::SYS_openat, 2)] {
            let unnamed = (libc::O_TMPFILE & !libc::O_DIRECTORY) as u32;
            filter.when(
                call,
                &[
                    argument(flags),
                    jump(ANY_BIT, unnamed, 0, 1),
                    step(RETURN, MISSING),
                    step(RETURN, ALLOW),
                ],
            );
        }
        let looked_at = step(AND, (THREAD | NOT_FOR_A_THREAD) as u32);
        filter.when_equal(libc::SYS_clone, &[argument(0), looked_at], THREAD);
        filter.when_equal(libc::SYS_fallocate, &[argument(1)], 0);
        filter.when_equal(libc::SYS_prctl, &[argument(0)], libc::PR_SET_NAME);
        for call in [libc::SYS_kill, libc::SYS_tgkill] {
            filter.own_process.push(filter.program.len() + 2);
            filter.when_equal(call, &[argument(0)], 0);
        }
        filter.when(
            libc::SYS_prlimit64,
            &[
                argument(2),
                jump(EQUAL, 0, 0, 3),
                argument_high(2),
                jump(EQUAL, 0, 0, 1),
                step(RETURN, ALLOW),
                step(RETURN, MISSING),
            ],
        );
        let mut control = vec![argument(1)];
        for (index, command) in DUPLICATE_AND_FLAGS.iter().enumerate() {
            control.push(jump(EQUAL, *command as u32, 9 - index as u8, 0));
        }
        control.extend([
            jump(EQUAL, libc::F_SETFL as u32, 1, 0),
            step(RETURN, MISSING),
            argument(2),
            jump(ANY_BIT, libc::O_ASYNC as u32, 0, 1),
            step(RETURN, MISSING),
            step(RETURN, ALLOW),
        ]);
        filter.when(libc::SYS_fcntl, &control);
        filter.program.push(step(RETURN, MISSING));
        filter
    }

    pub(super) fn only_signal(&mut self, process: u32) {
        for at in &self.own_process {
            self.program[*at].k = process;
        }
    }

    fn when(&mut self, call: libc::c_long, steps: &[sock_filter]) {
        let next = u8::try_from(steps.len()).unwrap_or(u8::MAX);
        self.program.push(jump(EQUAL, call as u32, 0, next));
        self.program.extend_from_slice(steps);
    }

    fn when_equal(&mut self, call: libc::c_long, load: &[sock_filter], value: libc::c_int) {
        let mut steps = load.to_vec();
        steps.extend([
            jump(EQUAL, value as u32, 0, 1),
            step(RETURN, ALLOW),
            step(RETURN, MISSING),
        ]);
        self.when(call, &steps);
    }
}
