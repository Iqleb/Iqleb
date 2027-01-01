use super::*;

pub(super) fn render_document(document: &DocxInspection, format: InputFormat) {
    match format {
        InputFormat::Markdown => out(format_args!(
            "mode:    bounded semantic Markdown inspection (read-only; unsupported syntax is warned)"
        )),
        InputFormat::Html => out(format_args!(
            "mode:    bounded semantic HTML inspection (read-only; scripts, styles and remote resources are reported, never run or fetched)"
        )),
        InputFormat::PlainText => out(format_args!(
            "mode:    semantic plain text inspection (read-only; plain text paragraphs)"
        )),
        InputFormat::Asciidoc | InputFormat::Rst => out(format_args!(
            "mode:    bounded semantic markup inspection (read-only; unsupported constructs are warned)"
        )),
        InputFormat::Epub => out(format_args!(
            "mode:    semantic EPUB inspection (read-only; reading order follows the package spine)"
        )),
        InputFormat::Odt => out(format_args!(
            "mode:    semantic ODT inspection (read-only; macros are refused and nothing is run)"
        )),
        InputFormat::Fb2 => out(format_args!(
            "mode:    semantic FictionBook inspection (read-only; notes follow the main body)"
        )),
        InputFormat::Rtf => out(format_args!(
            "mode:    semantic RTF inspection (read-only; dropped content is reported before conversion)"
        )),
        InputFormat::Rtfd => out(format_args!(
            "mode:    semantic RTFD bundle inspection (beta, macOS-first; read-only; symlinks and nested folders are refused)"
        )),
        InputFormat::TextClipping => out(format_args!(
            "mode:    semantic text clipping inspection (beta, macOS-first; read-only; resource-fork clippings require macOS)"
        )),
        InputFormat::Ipynb => out(format_args!(
            "mode:    semantic notebook inspection (read-only; nothing is run and active outputs are dropped)"
        )),
        InputFormat::Eml | InputFormat::Mbox => out(format_args!(
            "mode:    bounded semantic mail inspection (read-only; attachments are listed, never extracted, and remote content is never fetched)"
        )),
        _ => out(format_args!(
            "mode:    semantic DOCX inspection (read-only; no conversion or full Word compatibility)"
        )),
    }
    out(format_args!(
        "sections: {}",
        group_digits(document.sections as u64)
    ));
    out(format_args!(
        "paragraphs: {}",
        group_digits(document.paragraphs as u64)
    ));
    out(format_args!(
        "runs:     {}",
        group_digits(document.runs as u64)
    ));
    out(format_args!(
        "headings: {}",
        group_digits(document.headings as u64)
    ));
    out(format_args!(
        "tables:   {}",
        group_digits(document.tables as u64)
    ));
    out(format_args!(
        "images:   {}",
        group_digits(document.images as u64)
    ));
    out(format_args!(
        "links:    {}",
        group_digits(document.hyperlinks as u64)
    ));
    out(format_args!(
        "headers:  {} paragraphs",
        group_digits(document.header_paragraphs as u64)
    ));
    out(format_args!(
        "footers:  {} paragraphs",
        group_digits(document.footer_paragraphs as u64)
    ));
    out(format_args!(
        "text:     {} characters",
        group_digits(document.characters as u64)
    ));
    out(format_args!("preview:  {}", docx_preview(document)));

    render_diagnostics(&document.diagnostics, "document");
}

pub(super) fn render_pdf(pdf: &PdfInspection) {
    out(format_args!(
        "mode:    bounded semantic PDF inspection (read-only; no rendering or OCR)"
    ));
    out(format_args!("pages:   {}", group_digits(pdf.pages as u64)));
    out(format_args!(
        "text:    {} positioned blocks",
        group_digits(pdf.positioned_text as u64)
    ));
    out(format_args!("tables:  {}", group_digits(pdf.tables as u64)));
    out(format_args!("images:  {}", group_digits(pdf.images as u64)));
    out(format_args!(
        "fallback pages: {}",
        group_digits(pdf.image_fallback_pages as u64)
    ));
    out(format_args!(
        "preview:  {}",
        compact_preview(&pdf.text_preview, false)
    ));
    render_diagnostics(&pdf.diagnostics, "PDF");
}

pub(super) fn render_presentation(deck: &PresentationInspection) {
    let numbers = |slides: &[u32]| match slides {
        [] => "none".to_owned(),
        slides => slides
            .iter()
            .map(u32::to_string)
            .collect::<Vec<_>>()
            .join(", "),
    };
    out(format_args!(
        "mode:    beta PPTX inspection (read-only; nothing is rendered)"
    ));
    out(format_args!(
        "slides:  {}",
        group_digits(deck.slides as u64)
    ));
    if let (Some(width), Some(height)) = (deck.slide_width_emu, deck.slide_height_emu) {
        out(format_args!(
            "size:    {} × {} pt ({width} × {height} EMU)",
            emu_points(width),
            emu_points(height)
        ));
    }
    out(format_args!("hidden:  {}", numbers(&deck.hidden_slides)));
    out(format_args!(
        "notes:   {}",
        numbers(&deck.slides_with_notes)
    ));
    out(format_args!(
        "masters: {}, layouts: {}, themes: {}",
        deck.masters, deck.layouts, deck.themes
    ));
    out(format_args!(
        "objects: {} shapes, {} pictures, {} tables, {} groups",
        group_digits(deck.shapes as u64),
        group_digits(deck.pictures as u64),
        group_digits(deck.tables as u64),
        group_digits(deck.groups as u64)
    ));
    out(format_args!(
        "text:    {} paragraphs ({} right-to-left), {} characters",
        group_digits(deck.paragraphs as u64),
        group_digits(deck.right_to_left_paragraphs as u64),
        group_digits(deck.characters as u64)
    ));
    out(format_args!(
        "fonts:   {}",
        if deck.fonts.is_empty() {
            UNKNOWN_STAT.to_owned()
        } else {
            deck.fonts
                .iter()
                .map(|font| display_cell(font))
                .collect::<Vec<_>>()
                .join(", ")
        }
    ));
    for object in &deck.unsupported {
        out(format_args!(
            "unsupported: {} × {} (slides {})",
            object.kind,
            group_digits(object.count as u64),
            numbers(&object.slides)
        ));
    }
    out(format_args!(
        "preview:  {}",
        compact_preview(
            &deck.text_preview,
            deck.characters > deck.text_preview.chars().count()
        )
    ));
    render_diagnostics(&deck.diagnostics, "presentation");
}

fn emu_points(emu: i64) -> String {
    let hundredths = emu * 100 / 12_700;
    match hundredths % 100 {
        0 => (hundredths / 100).to_string(),
        rest => format!("{}.{:02}", hundredths / 100, rest.abs())
            .trim_end_matches('0')
            .to_owned(),
    }
}

pub(super) fn render_diagnostics(source: &[Diagnostic], default_location: &str) {
    let mut diagnostics = source.to_vec();
    diagnostics.sort_by(|left, right| diagnostic_key(left).cmp(&diagnostic_key(right)));
    if diagnostics.is_empty() {
        return;
    }
    out(format_args!(""));
    out(format_args!("warnings ({}):", diagnostics.len()));
    for diagnostic in &diagnostics {
        let location = diagnostic.location.package_part.clone().unwrap_or_else(|| {
            diagnostic
                .location
                .page
                .map(|page| format!("page {page}"))
                .unwrap_or_else(|| default_location.to_owned())
        });
        out(format_args!(
            "  {} [{}] {} ({location}): {}",
            severity_label(diagnostic.severity),
            diagnostic.code.as_str(),
            diagnostic.construct,
            diagnostic.message,
        ));
    }
}

pub(super) fn diagnostic_key(
    diagnostic: &Diagnostic,
) -> (&str, Option<u32>, Option<u32>, &str, &str, &str, &str) {
    (
        diagnostic.location.package_part.as_deref().unwrap_or(""),
        diagnostic.location.page,
        diagnostic.location.slide,
        diagnostic.location.object.as_deref().unwrap_or(""),
        diagnostic.code.as_str(),
        diagnostic.construct.as_str(),
        diagnostic.message.as_str(),
    )
}

pub(super) fn severity_label(severity: DiagnosticSeverity) -> &'static str {
    match severity {
        DiagnosticSeverity::Warning => "warning",
        DiagnosticSeverity::Error => "error",
    }
}

pub(super) fn docx_preview(document: &DocxInspection) -> String {
    compact_preview(
        &document.text_preview,
        document.characters > document.text_preview.chars().count(),
    )
}

pub(super) fn compact_preview(text: &str, known_truncated: bool) -> String {
    let mut preview = String::new();
    let mut pending_space = false;
    for character in text.chars() {
        if character.is_control() || character.is_whitespace() {
            pending_space = !preview.is_empty();
            continue;
        }
        if pending_space && preview.chars().count() < DOCUMENT_PREVIEW_CHARS {
            preview.push(' ');
        }
        pending_space = false;
        if preview.chars().count() == DOCUMENT_PREVIEW_CHARS {
            break;
        }
        preview.push(character);
    }
    let preview_chars = preview.chars().count();
    if preview_chars == 0 {
        return UNKNOWN_STAT.to_string();
    }
    if text.chars().count() > preview_chars || known_truncated {
        preview.push('…');
    }
    preview
}
