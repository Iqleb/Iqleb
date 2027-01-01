use super::*;

pub fn read_pdf(input: &Path) -> Result<PdfImportReport, PdfReadError> {
    read_pdf_with_control(input, &WorkControl::default(), &mut |_| Ok(()))
}

pub(crate) type PageCheck<'a> = &'a mut dyn FnMut(&DocumentPage) -> Result<(), SafetyError>;

pub(crate) fn read_pdf_with_control(
    input: &Path,
    control: &WorkControl,
    on_page: PageCheck<'_>,
) -> Result<PdfImportReport, PdfReadError> {
    read_pdf_as(input, control, on_page, false)
}

pub(crate) fn read_pdf_positioned_with_control(
    input: &Path,
    control: &WorkControl,
    on_page: PageCheck<'_>,
) -> Result<PdfImportReport, PdfReadError> {
    read_pdf_as(input, control, on_page, true)
}

fn read_pdf_as(
    input: &Path,
    control: &WorkControl,
    on_page: PageCheck<'_>,
    positioned: bool,
) -> Result<PdfImportReport, PdfReadError> {
    let path = input.display().to_string();
    let io_error = |source| PdfReadError::Io {
        path: path.clone(),
        source,
    };
    let refused = |error| safety_error(&path, error);
    let limits = ProcessingLimits::default();
    let mut file = File::open(input).map_err(io_error)?;
    let input_bytes = file.metadata().map_err(io_error)?.len();
    if input_bytes > limits.pdf.max_input_bytes {
        return Err(refused(SafetyError::limit(
            "pdf-input",
            "input bytes",
            input_bytes,
            limits.pdf.max_input_bytes,
        )));
    }
    let capacity = usize::try_from(input_bytes).map_err(|_| {
        refused(SafetyError::new(
            SafetyCode::LimitExceeded,
            "pdf-input",
            "input length is not addressable on this platform",
        ))
    })?;
    let mut bytes = Vec::new();
    bytes.try_reserve_exact(capacity).map_err(|_| {
        refused(SafetyError::new(
            SafetyCode::LimitExceeded,
            "pdf-input",
            "input allocation could not be reserved within the configured bound",
        ))
    })?;
    file.seek(SeekFrom::Start(0)).map_err(io_error)?;
    let mut chunk = [0_u8; 64 * 1024];
    loop {
        control.checkpoint().map_err(refused)?;
        let read = file.read(&mut chunk).map_err(io_error)?;
        if read == 0 {
            break;
        }
        bytes.extend_from_slice(&chunk[..read]);
    }
    if bytes.len() as u64 != input_bytes {
        return Err(refused(SafetyError::new(
            SafetyCode::Malformed,
            "pdf-input",
            "the PDF changed while it was being read",
        )));
    }

    control.checkpoint().map_err(refused)?;
    preflight_pdf(&bytes, &limits.pdf, control).map_err(refused)?;
    contained("pdf-import", control, || {
        parse_pdf_pages(&bytes, &limits, control, on_page, positioned)
    })
    .map_err(refused)
}
