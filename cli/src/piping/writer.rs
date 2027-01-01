use super::*;

pub(super) struct CountingWriter<W> {
    inner: W,
    written: u64,
    reader_closed: bool,
}

impl<W: Write> Write for CountingWriter<W> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let n = self.inner.write(buf).map_err(|error| self.note(error))?;
        self.written += n as u64;
        Ok(n)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.inner.flush().map_err(|error| self.note(error))
    }
}

impl<W> CountingWriter<W> {
    fn note(&mut self, error: std::io::Error) -> std::io::Error {
        self.reader_closed |= error.kind() == ErrorKind::BrokenPipe;
        error
    }
}

pub(super) fn stream_to_writer<W: Write>(
    writer: W,
    input_path: &Path,
    options: &ConvertOptions,
    format: InputFormat,
    input_label: &str,
    staged_path: Option<&Path>,
) -> Result<Option<ConvertReport>, String> {
    let mut counted = CountingWriter {
        inner: writer,
        written: 0,
        reader_closed: false,
    };
    let outcome = iqleb_core::convert_to_writer_with_cancellation(
        input_path,
        options,
        &mut counted,
        &CANCELLATION,
        |_| {},
    );
    if counted.reader_closed {
        return Ok(None);
    }
    outcome.map(Some).map_err(|error| {
        if error.kind() == "cancelled" {
            return format!(
                "Converting {input_label} was cancelled — what was already written to standard output stays there."
            );
        }
        let mut message = relabel_staged(&error.to_string(), staged_path);
        let rereads_as_text = iqleb_cli::column_types::is_delimited_text(format);
        if error.kind() == "value-out-of-range" && counted.written > 0 && rereads_as_text {
            message.push_str(
                " (bytes already written to standard output can't be withdrawn, so the conversion stops instead of re-reading the column as text — send the output to a file with -o, or for CSV/TSV/PSV/TXT re-run with --all-strings.)",
            );
        }
        message
    })
}
