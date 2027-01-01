#[allow(unsafe_code)]
pub fn cap_address_space(bytes: u64) {
    #[repr(C)]
    struct Rlimit {
        cur: u64,
        max: u64,
    }
    extern "C" {
        fn setrlimit(resource: u32, rlim: *const Rlimit) -> i32;
    }
    const RLIMIT_AS: u32 = 9;
    let limit = Rlimit {
        cur: bytes,
        max: bytes,
    };
    assert_eq!(unsafe { setrlimit(RLIMIT_AS, &limit) }, 0);
}

pub fn cap_address_space_above_current(headroom: u64) {
    let pages: u64 = std::fs::read_to_string("/proc/self/statm")
        .unwrap()
        .split_whitespace()
        .next()
        .unwrap()
        .parse()
        .unwrap();
    cap_address_space(pages * 4096 + headroom);
}
