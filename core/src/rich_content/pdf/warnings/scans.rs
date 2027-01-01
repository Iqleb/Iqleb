use super::*;

pub(in crate::rich_content::pdf) fn warn_inline_images(
    assembly: &mut PdfAssembly<'_, '_>,
) -> Result<(), SafetyError> {
    let tallies = [
        (
            std::mem::take(&mut assembly.inline_omitted),
            PdfReason::InlineImageNotJpeg,
            "is not a JPEG image in the bounded PDF-1 subset and was omitted.",
            "are not JPEG images in the bounded PDF-1 subset and were omitted.",
        ),
        (
            std::mem::take(&mut assembly.inline_decoded),
            PdfReason::InlineImageRemapped,
            "has a non-default /D or /Decode array that remaps its colours and was omitted.",
            "have a non-default /D or /Decode array that remaps their colours and were omitted.",
        ),
        (
            std::mem::take(&mut assembly.inline_unreadable),
            PdfReason::InlineImageUnreadable,
            "could not be read and was omitted.",
            "could not be read and were omitted.",
        ),
    ];
    for (tally, id, singular, plural) in tallies {
        if tally.count == 0 {
            continue;
        }
        let message = if tally.count == 1 {
            format!("This PDF inline image {singular}")
        } else {
            format!(
                "{} PDF inline images, the first on page {}, {plural}",
                tally.count, tally.first_page
            )
        };
        warn(
            assembly,
            Some(tally.first_page),
            "inline image",
            DiagnosticAction::Omitted,
            FidelityImpact::PartialContent,
            &message,
            id.reason()
                .with("count", tally.count)
                .with("page", tally.first_page),
        )?;
    }
    Ok(())
}

pub(in crate::rich_content::pdf) fn warn_outside_page(
    assembly: &mut PdfAssembly<'_, '_>,
) -> Result<(), SafetyError> {
    let tally = std::mem::take(&mut assembly.outside);
    if tally.pages == 0 {
        return Ok(());
    }
    let counted = |count: u64, noun: &str, plural: &str| {
        format!("{count} {}", if count == 1 { noun } else { plural })
    };
    let subject = match (tally.text, tally.pictures) {
        (text, 0) => counted(text, "text piece", "text pieces"),
        (0, pictures) => counted(pictures, "picture", "pictures"),
        (text, pictures) => format!(
            "{} and {}",
            counted(text, "text piece", "text pieces"),
            counted(pictures, "picture", "pictures")
        ),
    };
    let position = if tally.pages == 1 {
        format!("page {}", tally.first_page)
    } else {
        format!(
            "{} pages, the first on page {},",
            tally.pages, tally.first_page
        )
    };
    let verb = if tally.text + tally.pictures == 1 {
        "lies"
    } else {
        "lie"
    };
    let id = match (tally.text, tally.pictures, tally.pages == 1) {
        (_, 0, true) => PdfReason::OutsidePageTextOnPage,
        (_, 0, false) => PdfReason::OutsidePageTextOnPages,
        (0, _, true) => PdfReason::OutsidePagePicturesOnPage,
        (0, _, false) => PdfReason::OutsidePagePicturesOnPages,
        (_, 1, true) => PdfReason::OutsidePageTextAndPictureOnPage,
        (_, 1, false) => PdfReason::OutsidePageTextAndPictureOnPages,
        (_, _, true) => PdfReason::OutsidePageTextAndPicturesOnPage,
        (_, _, false) => PdfReason::OutsidePageTextAndPicturesOnPages,
    };
    let leading = if tally.pictures == 0 || tally.text == 0 {
        tally.text + tally.pictures
    } else {
        tally.text
    };
    let mut reason = id
        .reason()
        .with("count", leading)
        .with("page", tally.first_page);
    if tally.pictures > 1 && tally.text > 0 {
        reason = reason.with("pictures", tally.pictures);
    }
    if tally.pages > 1 {
        reason = reason.with("pages", tally.pages);
    }
    warn(
        assembly,
        Some(tally.first_page),
        "content outside the page",
        DiagnosticAction::Omitted,
        FidelityImpact::PartialContent,
        &format!(
            "{subject} of this PDF {verb} entirely outside the page's visible box (its CropBox, else its MediaBox) on {position} and {} omitted.",
            if tally.text + tally.pictures == 1 {
                "was"
            } else {
                "were"
            }
        ),
        reason,
    )
}

pub(in crate::rich_content::pdf) fn warn_optional_content(
    assembly: &mut PdfAssembly<'_, '_>,
) -> Result<(), SafetyError> {
    let tallies = [
        (
            std::mem::take(&mut assembly.layers_hidden),
            PdfReason::OptionalContentHidden,
            "is switched off in the default viewing state and was omitted.",
            "are switched off in the default viewing state and were omitted.",
            DiagnosticAction::Omitted,
            FidelityImpact::PartialContent,
        ),
        (
            std::mem::take(&mut assembly.layers_unresolved),
            PdfReason::OptionalContentUnresolved,
            "could not be evaluated and was kept.",
            "could not be evaluated and were kept.",
            DiagnosticAction::Normalized,
            FidelityImpact::Minor,
        ),
    ];
    for (tally, id, singular, plural, action, impact) in tallies {
        if tally.count == 0 {
            continue;
        }
        let message = if tally.count == 1 {
            format!(
                "1 PDF optional content use, on page {}, {singular}",
                tally.first_page
            )
        } else {
            format!(
                "{} PDF optional content uses, the first on page {}, {plural}",
                tally.count, tally.first_page
            )
        };
        warn(
            assembly,
            Some(tally.first_page),
            "optional content",
            action,
            impact,
            &message,
            id.reason()
                .with("count", tally.count)
                .with("page", tally.first_page),
        )?;
    }
    Ok(())
}

pub(in crate::rich_content::pdf) fn warn_invisible_text(
    assembly: &mut PdfAssembly<'_, '_>,
) -> Result<(), SafetyError> {
    let omitted = std::mem::take(&mut assembly.invisible_text);
    let kept = std::mem::take(&mut assembly.kept_invisible_text);
    for (tally, pages, action, outcome, ids) in [
        (
            omitted,
            assembly.invisible_pages,
            DiagnosticAction::Omitted,
            "omitted.",
            [
                PdfReason::InvisibleTextOmitted,
                PdfReason::InvisibleTextOmittedOnPages,
            ],
        ),
        (
            kept,
            assembly.kept_invisible_pages,
            DiagnosticAction::Substituted,
            "kept because the page image could not be embedded, so the page is only its recognised text.",
            [
                PdfReason::InvisibleTextKept,
                PdfReason::InvisibleTextKeptOnPages,
            ],
        ),
    ] {
        if tally.count == 0 {
            continue;
        }
        let subject = match (tally.count, pages) {
            (1, _) => format!("1 PDF text run, on page {},", tally.first_page),
            (count, 1) => format!("{count} PDF text runs, all on page {},", tally.first_page),
            (count, pages) => format!(
                "{count} PDF text runs on {pages} pages, the first on page {},",
                tally.first_page
            ),
        };
        let message = format!(
            "{subject} drawn in an invisible text rendering mode (3 or 7, the layer OCR software adds over a scan) {} {outcome}",
            if tally.count == 1 { "was" } else { "were" }
        );
        warn(
            assembly,
            Some(tally.first_page),
            "invisible text",
            action,
            FidelityImpact::PartialContent,
            &message,
            if pages > 1 {
                ids[1]
                    .reason()
                    .with("count", tally.count)
                    .with("pages", pages)
                    .with("page", tally.first_page)
            } else {
                ids[0]
                    .reason()
                    .with("count", tally.count)
                    .with("page", tally.first_page)
            },
        )?;
    }
    Ok(())
}
