use std::io::{Error, Result};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::sync::mpsc::Sender;

use libc::c_int;

const RECEIVE: libc::c_ulong = 0xc050_2100;
const ANSWER: libc::c_ulong = 0xc018_2101;
const CONTINUE: u32 = 1;
const MAX_THREADS: u64 = 128;
const MAX_OPEN_FILES: u64 = 64;

#[repr(C)]
#[derive(Default)]
struct Question {
    id: u64,
    process: u32,
    flags: u32,
    call: c_int,
    architecture: u32,
    instruction: u64,
    arguments: [u64; 6],
}

#[repr(C)]
struct Reply {
    id: u64,
    value: i64,
    error: i32,
    flags: u32,
}

pub(super) fn answer(socket: OwnedFd, reached: &Sender<()>) {
    let Some(listener) = receive(&socket) else {
        return;
    };
    let mut started = false;
    while wait(&listener) {
        let mut question = Question::default();
        if unsafe { libc::ioctl(listener.as_raw_fd(), RECEIVE, &mut question) } != 0 {
            continue;
        }
        let refusal = if i64::from(question.call) == libc::SYS_execve {
            let again = std::mem::replace(&mut started, true);
            let allowed = !again
                && limit(
                    question.process,
                    libc::RLIMIT_NOFILE,
                    MAX_OPEN_FILES,
                    MAX_OPEN_FILES,
                )
                .is_ok();
            if allowed {
                let _ = reached.send(());
            }
            (!allowed).then_some(libc::EPERM)
        } else {
            (status(question.process, "Threads:").unwrap_or(u64::MAX) >= MAX_THREADS)
                .then_some(libc::EAGAIN)
        };
        let reply = Reply {
            id: question.id,
            value: 0,
            error: -refusal.unwrap_or(0),
            flags: if refusal.is_some() { 0 } else { CONTINUE },
        };
        unsafe { libc::ioctl(listener.as_raw_fd(), ANSWER, &reply) };
    }
}

fn wait(listener: &OwnedFd) -> bool {
    let mut waiting = libc::pollfd {
        fd: listener.as_raw_fd(),
        events: libc::POLLIN,
        revents: 0,
    };
    while unsafe { libc::poll(&mut waiting, 1, -1) } < 1 {}
    waiting.revents & libc::POLLIN != 0
}

pub(super) fn status(process: u32, name: &str) -> Option<u64> {
    std::fs::read_to_string(format!("/proc/{process}/status"))
        .ok()?
        .lines()
        .find_map(|line| line.strip_prefix(name))?
        .split_whitespace()
        .next()?
        .parse()
        .ok()
}

pub(super) fn limit(
    process: u32,
    resource: libc::__rlimit_resource_t,
    soft: u64,
    hard: u64,
) -> Result<()> {
    let limit = libc::rlimit {
        rlim_cur: soft,
        rlim_max: hard,
    };
    let old = std::ptr::null_mut();
    match unsafe { libc::prlimit(process as libc::pid_t, resource, &limit, old) } {
        0 => Ok(()),
        _ => Err(Error::last_os_error()),
    }
}

fn receive(socket: &OwnedFd) -> Option<OwnedFd> {
    let mut byte = [0u8];
    let mut part = libc::iovec {
        iov_base: byte.as_mut_ptr().cast(),
        iov_len: 1,
    };
    let mut control = [0u64; 4];
    unsafe {
        let mut message: libc::msghdr = std::mem::zeroed();
        message.msg_iov = &mut part;
        message.msg_iovlen = 1;
        message.msg_control = control.as_mut_ptr().cast();
        message.msg_controllen = size_of_val(&control);
        let flags = libc::MSG_CMSG_CLOEXEC;
        if libc::recvmsg(socket.as_raw_fd(), &mut message, flags) != 1 {
            return None;
        }
        let header = libc::CMSG_FIRSTHDR(&message);
        if header.is_null() || (*header).cmsg_type != libc::SCM_RIGHTS {
            return None;
        }
        let listener = libc::CMSG_DATA(header).cast::<c_int>().read_unaligned();
        Some(OwnedFd::from_raw_fd(listener))
    }
}
