use super::*;

const OBJECT_STREAM_SHARE: u64 = 16;
const CACHE_SHARE: u64 = 8;
const CACHE_HEADROOM: u64 = 4;

#[derive(Clone, Debug, Default)]
pub(crate) struct BudgetState {
    objects: u64,
    pages: u64,
    pub(super) retained_bytes: u64,
    pub(super) cached_bytes: u64,
    pub(super) cache_generation: u64,
    decoded_stream_bytes: u64,
    interpreted_bytes: u64,
    text_bytes: u64,
    traversals: u64,
    pub(super) reference_depth: usize,
    pub(super) active_references: HashSet<PdfObjectRef>,
}

impl BudgetState {
    fn retained_total(&mut self, additional: u64, limit: u64) -> Result<u64, SafetyError> {
        let reduced = limit.saturating_sub(self.cached_bytes);
        match checked_total(
            self.retained_bytes,
            additional,
            reduced,
            "retained parser bytes",
        ) {
            Err(_) if self.cached_bytes > 0 => {
                self.cached_bytes = 0;
                self.cache_generation += 1;
                checked_total(
                    self.retained_bytes,
                    additional,
                    limit,
                    "retained parser bytes",
                )
            }
            result => result,
        }
    }
}

#[derive(Clone)]
pub(crate) struct PdfBudget<'a> {
    limits: PdfLimits,
    control: &'a WorkControl,
    state: Rc<RefCell<BudgetState>>,
}

impl<'a> PdfBudget<'a> {
    pub(crate) fn new(limits: PdfLimits, control: &'a WorkControl) -> Self {
        Self {
            limits,
            control,
            state: Rc::new(RefCell::new(BudgetState::default())),
        }
    }

    pub(crate) fn object(&mut self, retained_bytes: u64) -> Result<(), SafetyError> {
        self.control.checkpoint()?;
        let mut state = self.state.borrow_mut();
        let objects = checked_total(state.objects, 1, self.limits.max_objects, "objects")?;
        let retained = state.retained_total(retained_bytes, self.limits.max_retained_bytes)?;
        state.objects = objects;
        state.retained_bytes = retained;
        Ok(())
    }

    pub(crate) fn object_stream_scope(&self, remaining: u64) -> Self {
        let mut scoped = self.clone();
        scoped.limits.max_stream_bytes =
            (scoped.limits.max_stream_bytes / OBJECT_STREAM_SHARE).min(remaining);
        scoped
    }

    pub(crate) fn object_limit(&self) -> u64 {
        self.limits.max_objects
    }

    pub(crate) fn compressed_entries(&self, entries: u64) -> Result<(), SafetyError> {
        self.control.checkpoint()?;
        checked_total(
            0,
            entries,
            self.limits.max_objects,
            "compressed cross-reference entries",
        )
        .map(|_| ())
    }

    pub(crate) fn page(&mut self) -> Result<(), SafetyError> {
        self.control.checkpoint()?;
        let mut state = self.state.borrow_mut();
        state.pages = checked_total(state.pages, 1, self.limits.max_pages, "pages")?;
        Ok(())
    }

    pub(crate) fn snapshot(&self) -> BudgetState {
        self.state.borrow().clone()
    }

    pub(crate) fn restore(&self, state: BudgetState) {
        let mut current = self.state.borrow_mut();
        let (cached_bytes, cache_generation) = (current.cached_bytes, current.cache_generation);
        *current = state;
        current.cached_bytes = cached_bytes;
        current.cache_generation = cache_generation;
    }

    pub(crate) fn current_page(&self) -> u64 {
        self.state.borrow().pages
    }

    pub(crate) fn interpreted(&mut self, content_bytes: u64) -> Result<(), SafetyError> {
        self.control.checkpoint()?;
        let mut state = self.state.borrow_mut();
        let observed = state.interpreted_bytes.saturating_add(content_bytes);
        let limit = self.limits.max_interpreted_content_bytes;
        if observed > limit {
            return Err(SafetyError::limit(
                "pdf-budget",
                "interpreted content stream bytes",
                observed,
                limit,
            )
            .with_detail(format!(
                "interpreted content stream bytes across pages reached {observed} on page {}, above the {limit} limit; drawing operators count, and a smaller file or fewer pages converts",
                state.pages
            )));
        }
        state.interpreted_bytes = observed;
        Ok(())
    }

    pub(crate) fn retain(&mut self, retained_bytes: u64) -> Result<(), SafetyError> {
        self.control.checkpoint()?;
        let mut state = self.state.borrow_mut();
        state.retained_bytes =
            state.retained_total(retained_bytes, self.limits.max_retained_bytes)?;
        Ok(())
    }

    pub(crate) fn cache_reserve(&self, bytes: u64) -> Option<PdfCacheGuard> {
        let limit = self.limits.max_retained_bytes;
        let mut state = self.state.borrow_mut();
        let cached = state.cached_bytes.checked_add(bytes)?;
        let committed = cached.checked_add(state.retained_bytes)?;
        if cached > limit / CACHE_SHARE || committed > limit - limit / CACHE_HEADROOM {
            return None;
        }
        state.cached_bytes = cached;
        let generation = state.cache_generation;
        drop(state);
        Some(PdfCacheGuard {
            state: self.state.clone(),
            bytes,
            generation,
        })
    }

    pub(crate) fn cache_generation(&self) -> u64 {
        self.state.borrow().cache_generation
    }

    #[cfg(test)]
    pub(crate) fn cached_bytes(&self) -> u64 {
        self.state.borrow().cached_bytes
    }

    pub(crate) fn retain_scoped(
        &mut self,
        retained_bytes: u64,
    ) -> Result<PdfRetainGuard, SafetyError> {
        self.retain(retained_bytes)?;
        Ok(PdfRetainGuard {
            state: self.state.clone(),
            bytes: retained_bytes,
        })
    }

    pub(crate) fn decoded_stream_chunk(
        &mut self,
        compressed_bytes: u64,
        decoded_so_far: u64,
        additional_bytes: u64,
    ) -> Result<(), SafetyError> {
        self.control.checkpoint()?;
        let decoded = decoded_so_far.saturating_add(additional_bytes);
        let per_stream_limit = expansion_ceiling(compressed_bytes, self.limits.max_stream_bytes);
        if decoded > per_stream_limit {
            return Err(SafetyError::limit(
                "pdf-budget",
                "decoded stream bytes",
                decoded,
                per_stream_limit,
            ));
        }
        let mut state = self.state.borrow_mut();
        state.decoded_stream_bytes = checked_total(
            state.decoded_stream_bytes,
            additional_bytes,
            self.limits.max_all_stream_bytes,
            "total decoded stream bytes",
        )?;
        Ok(())
    }

    pub(crate) fn text(&mut self, decoded_bytes: u64) -> Result<(), SafetyError> {
        self.control.checkpoint()?;
        let mut state = self.state.borrow_mut();
        state.text_bytes = checked_total(
            state.text_bytes,
            decoded_bytes,
            self.limits.max_text_bytes,
            "decoded text bytes",
        )?;
        Ok(())
    }

    pub(crate) fn resolve(
        &mut self,
        object: PdfObjectRef,
    ) -> Result<PdfReferenceGuard, SafetyError> {
        self.control.checkpoint()?;
        let mut state = self.state.borrow_mut();
        let traversals = checked_total(
            state.traversals,
            1,
            self.limits.max_reference_traversals,
            "reference traversals",
        )?;
        if state.active_references.contains(&object) {
            return Err(SafetyError::target(
                SafetyCode::Malformed,
                "pdf-budget",
                format!("{} {} R", object.object_number, object.generation),
                "cyclic PDF object reference",
            ));
        }
        let depth = state.reference_depth.saturating_add(1);
        if depth > self.limits.max_reference_chain {
            return Err(SafetyError::limit(
                "pdf-budget",
                "reference chain depth",
                depth as u64,
                self.limits.max_reference_chain as u64,
            ));
        }

        state.traversals = traversals;
        state.reference_depth = depth;
        state.active_references.insert(object);
        drop(state);
        Ok(PdfReferenceGuard {
            state: self.state.clone(),
            object,
        })
    }

    pub(crate) fn encrypted(&self) -> Result<(), SafetyError> {
        self.control.checkpoint()?;
        Err(SafetyError::new(
            SafetyCode::Encrypted,
            "pdf-budget",
            "this PDF is encrypted (password or permission protection) and Iqleb does not read encrypted PDFs; save an unprotected copy, for example by printing it to PDF, and convert that",
        ))
    }

    pub(crate) fn external_action(&self, action: PdfActionKind) -> Result<(), SafetyError> {
        self.control.checkpoint()?;
        Err(SafetyError::new(
            action.safety_code(),
            "pdf-budget",
            format!("PDF {} action is refused", action.name()),
        ))
    }
}

pub(super) fn checked_total(
    current: u64,
    additional: u64,
    limit: u64,
    resource: &'static str,
) -> Result<u64, SafetyError> {
    let observed = current.saturating_add(additional);
    if observed > limit {
        Err(SafetyError::limit("pdf-budget", resource, observed, limit))
    } else {
        Ok(observed)
    }
}
