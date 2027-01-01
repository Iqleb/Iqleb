use super::*;

pub(crate) fn preflight_pdf(
    input: &[u8],
    limits: &PdfLimits,
    control: &WorkControl,
) -> Result<(), SafetyError> {
    control.checkpoint()?;

    let input_bytes = input.len() as u64;
    if input_bytes > limits.max_input_bytes {
        return Err(SafetyError::limit(
            "pdf-envelope",
            "input bytes",
            input_bytes,
            limits.max_input_bytes,
        ));
    }

    if !find_marker(
        &input[..input
            .len()
            .min(PDF_HEADER_SEARCH_BYTES.saturating_add(b"%PDF-".len()))],
        b"%PDF-",
        control,
    )? {
        return Err(SafetyError::new(
            SafetyCode::Malformed,
            "pdf-envelope",
            "PDF header was not found near the start of the input",
        ));
    }

    let tail_start = input.len().saturating_sub(PDF_TRAILER_SEARCH_BYTES);
    if !find_marker(&input[tail_start..], b"%%EOF", control)? {
        return Err(SafetyError::new(
            SafetyCode::Malformed,
            "pdf-envelope",
            "PDF end marker was not found in the bounded trailer window",
        ));
    }

    control.checkpoint()
}

pub(super) fn find_marker(
    bytes: &[u8],
    marker: &[u8],
    control: &WorkControl,
) -> Result<bool, SafetyError> {
    if bytes.len() < marker.len() {
        return Ok(false);
    }

    for (index, candidate) in bytes.windows(marker.len()).enumerate() {
        if index % CHECK_INTERVAL_BYTES == 0 {
            control.checkpoint()?;
        }
        if candidate == marker {
            return Ok(true);
        }
    }
    Ok(false)
}
