use super::*;
use std::panic::{self, AssertUnwindSafe};

fn depth() -> u32 {
    DEPTH.with(|d| d.get())
}

#[test]
fn the_region_is_closed_outside_a_guard() {
    assert_eq!(depth(), 0);
    {
        let _r = enter();
        assert_eq!(depth(), 1);
    }
    assert_eq!(depth(), 0);
}

#[test]
fn guards_nest() {
    let _outer = enter();
    {
        let _inner = enter();
        assert_eq!(depth(), 2);
    }
    assert_eq!(depth(), 1);
}

#[test]
fn unwinding_out_of_a_guard_restores_the_depth() {
    let caught = panic::catch_unwind(AssertUnwindSafe(|| {
        let _r = enter();
        assert_eq!(depth(), 1);
        panic!("boom");
    }));
    assert!(caught.is_err());
    assert_eq!(depth(), 0);
}
