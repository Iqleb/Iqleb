use std::ffi::{CStr, CString};
use std::io::{Error, Result};
use std::os::fd::RawFd;

use libc::{c_int, c_long, sock_filter, sock_fprog};

use super::filter::Filter;

pub(super) const INPUT: RawFd = 3;
pub(super) const STEP: i32 = 1000;
const FILTER_MODE: u32 = 1;
const NEW_LISTENER: u32 = 8;
const NO_CAPABILITIES: [u32; 2] = [0x2008_0522, 0];
const CLOSE_ON_EXEC: u32 = 4;

pub(super) struct Child {
    pub(super) launcher: libc::pid_t,
    pub(super) limits: [(libc::__rlimit_resource_t, u64, u64); 5],
    pub(super) rules: RawFd,
    pub(super) asking: Vec<sock_filter>,
    pub(super) socket: RawFd,
    pub(super) input: RawFd,
    pub(super) filter: Filter,
    pub(super) decoy: CString,
    pub(super) beside_decoy: CString,
}

fn at(step: i32, result: impl Into<c_long>) -> Result<c_long> {
    match result.into() {
        ..0 => {
            let error = Error::last_os_error().raw_os_error().unwrap_or(0);
            Err(Error::from_raw_os_error(step * STEP + error))
        }
        result => Ok(result),
    }
}

fn unproven(step: i32) -> Result<()> {
    Err(Error::from_raw_os_error(step * STEP))
}

impl Child {
    pub(super) unsafe fn enter(&mut self) -> Result<()> {
        at(1, libc::setsid())?;
        at(1, libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL))?;
        if libc::getppid() != self.launcher {
            return unproven(1);
        }
        for (resource, soft, hard) in self.limits {
            let limit = libc::rlimit {
                rlim_cur: soft,
                rlim_max: hard,
            };
            at(2, libc::setrlimit(resource, &limit))?;
        }
        at(3, libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0))?;
        at(
            4,
            libc::syscall(libc::SYS_landlock_restrict_self, self.rules, 0u32),
        )?;
        let nothing = [0u32; 6];
        let header = NO_CAPABILITIES.as_ptr();
        at(5, libc::syscall(libc::SYS_capset, header, nothing.as_ptr()))?;
        let listener = load(6, &mut self.asking, NEW_LISTENER)?;
        send(self.socket, listener as c_int)?;
        at(6, libc::close(listener as c_int))?;
        if self.input == INPUT {
            at(7, libc::fcntl(INPUT, libc::F_SETFD, 0))?;
        } else {
            at(7, libc::dup2(self.input, INPUT))?;
        }
        let first = INPUT as u32 + 1;
        at(
            7,
            libc::syscall(libc::SYS_close_range, first, u32::MAX, CLOSE_ON_EXEC),
        )?;
        self.filter.only_signal(libc::getpid() as u32);
        load(8, &mut self.filter.program, 0)?;
        self.prove()
    }

    unsafe fn prove(&self) -> Result<()> {
        let unnamed = libc::socket(libc::AF_UNIX, libc::SOCK_STREAM, 0);
        if unnamed != -1 || errno() != libc::ENOSYS {
            return unproven(9);
        }
        if libc::socket(libc::AF_INET, libc::SOCK_DGRAM, 0) != -1 {
            return unproven(9);
        }
        refused(c"/", libc::O_RDONLY | libc::O_DIRECTORY)?;
        let readable = at(10, libc::open(self.decoy.as_ptr(), libc::O_RDONLY))?;
        at(10, libc::close(readable as c_int))?;
        refused(&self.decoy, libc::O_RDONLY | libc::O_TRUNC)?;
        refused(&self.decoy, libc::O_WRONLY)?;
        refused(&self.beside_decoy, libc::O_WRONLY | libc::O_CREAT)?;
        match libc::syscall(libc::SYS_clone, libc::SIGCHLD, 0, 0, 0, 0) {
            -1 => {}
            0 => libc::_exit(0),
            _ => return unproven(11),
        }
        if libc::prctl(libc::PR_GET_NO_NEW_PRIVS, 0, 0, 0, 0) != -1 {
            return unproven(12);
        }
        Ok(())
    }
}

unsafe fn errno() -> c_int {
    *libc::__errno_location()
}

unsafe fn refused(path: &CStr, flags: c_int) -> Result<()> {
    if libc::open(path.as_ptr(), flags, 0o600) == -1 && errno() == libc::EACCES {
        Ok(())
    } else {
        unproven(10)
    }
}

unsafe fn load(step: i32, filter: &mut [sock_filter], flags: u32) -> Result<c_long> {
    let program = sock_fprog {
        len: filter.len() as u16,
        filter: filter.as_mut_ptr(),
    };
    at(
        step,
        libc::syscall(libc::SYS_seccomp, FILTER_MODE, flags, &program),
    )
}

unsafe fn send(socket: RawFd, listener: c_int) -> Result<()> {
    let mut byte = [1u8];
    let mut part = libc::iovec {
        iov_base: byte.as_mut_ptr().cast(),
        iov_len: 1,
    };
    let mut control = [0u64; 4];
    let mut message: libc::msghdr = std::mem::zeroed();
    message.msg_iov = &mut part;
    message.msg_iovlen = 1;
    message.msg_control = control.as_mut_ptr().cast();
    message.msg_controllen = libc::CMSG_SPACE(size_of::<c_int>() as u32) as usize;
    let header = libc::CMSG_FIRSTHDR(&message);
    (*header).cmsg_level = libc::SOL_SOCKET;
    (*header).cmsg_type = libc::SCM_RIGHTS;
    (*header).cmsg_len = libc::CMSG_LEN(size_of::<c_int>() as u32) as usize;
    libc::CMSG_DATA(header)
        .cast::<c_int>()
        .write_unaligned(listener);
    at(6, libc::sendmsg(socket, &message, 0) as c_long)?;
    Ok(())
}
