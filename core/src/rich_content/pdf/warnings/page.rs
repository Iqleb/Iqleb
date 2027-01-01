use super::*;

const MAX_PREALLOCATED_ITEMS: usize = 64 * 1024;

pub(in crate::rich_content::pdf) fn warn_page(
    assembly: &mut PdfAssembly<'_, '_>,
    page: u32,
    kind: PageWarning,
    count: usize,
) -> Result<(), SafetyError> {
    let construct = kind.construct();
    let tally = assembly
        .page_warnings
        .entry(construct.clone())
        .or_insert(PageTally {
            kind: kind.clone(),
            first_page: page,
            last_page: 0,
            entries: 0,
            pages: 0,
            count: 0,
            collapsed: false,
        });
    tally.entries += 1;
    if tally.last_page != page {
        tally.last_page = page;
        tally.pages += 1;
    }
    tally.count += count as u64;
    if tally.collapsed {
        return Ok(());
    }
    if assembly.diagnostics.len() >= MAX_DIAGNOSTICS {
        collapse_page_warnings(assembly)?;
        if assembly.page_warnings[&construct].collapsed {
            return Ok(());
        }
    }
    push_diagnostic(
        &mut assembly.diagnostics,
        kind.diagnostic(page, count as u64, 1)?,
    )
}

pub(super) fn collapse_page_warnings(
    assembly: &mut PdfAssembly<'_, '_>,
) -> Result<(), SafetyError> {
    let mut collapsing = Vec::new();
    for (construct, tally) in &mut assembly.page_warnings {
        if tally.entries > 1 && !tally.collapsed {
            tally.collapsed = true;
            collapsing.push(construct.clone());
        }
    }
    if collapsing.is_empty() {
        return Ok(());
    }
    let mut kept = Vec::with_capacity(assembly.diagnostics.len().min(MAX_PREALLOCATED_ITEMS));
    let mut summarised = BTreeSet::new();
    for existing in std::mem::take(&mut assembly.diagnostics) {
        if !collapsing.contains(&existing.construct) {
            kept.push(existing);
        } else if summarised.insert(existing.construct.clone()) {
            kept.push(page_summary(&assembly.page_warnings[&existing.construct])?);
        }
    }
    assembly.diagnostics = kept;
    Ok(())
}

pub(super) fn page_summary(tally: &PageTally) -> Result<Diagnostic, SafetyError> {
    tally
        .kind
        .diagnostic(tally.first_page, tally.count, tally.pages)
}

pub(in crate::rich_content::pdf) fn refresh_page_summaries(
    assembly: &mut PdfAssembly<'_, '_>,
) -> Result<(), SafetyError> {
    for existing in &mut assembly.diagnostics {
        if let Some(tally) = assembly
            .page_warnings
            .get(&existing.construct)
            .filter(|tally| tally.collapsed)
        {
            *existing = page_summary(tally)?;
        }
    }
    Ok(())
}
