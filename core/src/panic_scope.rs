use std::cell::Cell;

thread_local! {
    static DEPTH: Cell<u32> = const { Cell::new(0) };
}

pub(crate) struct Recovered {
    _not_send: std::marker::PhantomData<*const ()>,
}

impl Drop for Recovered {
    fn drop(&mut self) {
        DEPTH.with(|d| d.set(d.get().saturating_sub(1)));
    }
}

pub(crate) fn enter() -> Recovered {
    DEPTH.with(|d| d.set(d.get().saturating_add(1)));
    Recovered {
        _not_send: std::marker::PhantomData,
    }
}

pub fn in_recovered_region() -> bool {
    DEPTH.with(|d| d.get()) > 0 || iqleb_image::in_contained_svg_step()
}

#[cfg(test)]
mod tests;
