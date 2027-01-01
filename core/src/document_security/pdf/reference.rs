use super::*;

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub(crate) struct PdfObjectRef {
    pub(super) object_number: u32,
    pub(super) generation: u16,
}

impl PdfObjectRef {
    pub(crate) const fn new(object_number: u32, generation: u16) -> Self {
        Self {
            object_number,
            generation,
        }
    }
}

#[derive(Debug)]
pub(crate) struct PdfReferenceGuard {
    pub(super) state: Rc<RefCell<BudgetState>>,
    pub(super) object: PdfObjectRef,
}

impl Drop for PdfReferenceGuard {
    fn drop(&mut self) {
        let mut state = self.state.borrow_mut();
        state.reference_depth = state.reference_depth.saturating_sub(1);
        state.active_references.remove(&self.object);
    }
}

#[derive(Debug)]
pub(crate) struct PdfRetainGuard {
    pub(super) state: Rc<RefCell<BudgetState>>,
    pub(super) bytes: u64,
}

pub(crate) struct PdfCacheGuard {
    pub(super) state: Rc<RefCell<BudgetState>>,
    pub(super) bytes: u64,
    pub(super) generation: u64,
}

impl Drop for PdfCacheGuard {
    fn drop(&mut self) {
        let mut state = self.state.borrow_mut();
        if state.cache_generation == self.generation {
            state.cached_bytes = state.cached_bytes.saturating_sub(self.bytes);
        }
    }
}

impl Drop for PdfRetainGuard {
    fn drop(&mut self) {
        let mut state = self.state.borrow_mut();
        state.retained_bytes = state.retained_bytes.saturating_sub(self.bytes);
    }
}
