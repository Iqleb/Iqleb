use std::cell::Cell;
use std::marker::PhantomData;
use std::panic::{catch_unwind, AssertUnwindSafe};

use super::invalid;
use crate::ImageError;

thread_local! {
    static DEPTH: Cell<u32> = const { Cell::new(0) };
}

#[cfg(test)]
thread_local! {
    static STEPS_LEFT: Cell<u32> = const { Cell::new(u32::MAX) };
}

pub(super) struct Step(PhantomData<*const ()>);

impl Drop for Step {
    fn drop(&mut self) {
        DEPTH.set(DEPTH.get().saturating_sub(1));
    }
}

pub(super) fn enter() -> Step {
    DEPTH.set(DEPTH.get().saturating_add(1));
    Step(PhantomData)
}

pub fn in_contained_svg_step() -> bool {
    DEPTH.get() > 0
}

pub(super) fn contained<T>(source: &str, work: impl FnOnce() -> T) -> Result<T, ImageError> {
    catch_unwind(AssertUnwindSafe(|| {
        let _step = enter();
        #[cfg(test)]
        assert_ne!(STEPS_LEFT.replace(STEPS_LEFT.get().wrapping_sub(1)), 0);
        work()
    }))
    .map_err(|_| invalid(source, "the SVG reader stopped on a damaged drawing"))
}

#[cfg(test)]
mod tests;
