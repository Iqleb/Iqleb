pub(crate) fn charge<E>(
    peak: &mut usize,
    budget: usize,
    bytes: usize,
    refusal: impl FnOnce() -> E,
) -> Result<(), E> {
    *peak = (*peak).max(bytes);
    if bytes > budget {
        return Err(refusal());
    }
    Ok(())
}
