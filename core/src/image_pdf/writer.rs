use std::fmt;
use std::io::{self, Write};

use flate2::write::ZlibEncoder;
use flate2::Compression;

pub(crate) const MAX_PDF_BYTES: u64 = 9_999_999_999;

const HEADER: &[u8] = b"%PDF-1.7\n%\xE2\xE3\xCF\xD3\n";

#[derive(Debug)]
pub(crate) struct OutputTooLarge;

impl fmt::Display for OutputTooLarge {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "the PDF would pass {MAX_PDF_BYTES} bytes")
    }
}

impl std::error::Error for OutputTooLarge {}

#[derive(Debug)]
pub(crate) struct SinkFailed(pub(crate) io::Error);

impl fmt::Display for SinkFailed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl std::error::Error for SinkFailed {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ObjectId(usize);

impl fmt::Display for ObjectId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} 0 R", self.0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Filter {
    Stored,
    Flate,
}

struct Counted<W> {
    inner: W,
    written: u64,
}

impl<W: Write> Write for Counted<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let room = MAX_PDF_BYTES - self.written;
        if buf.len() as u64 > room {
            return Err(io::Error::other(OutputTooLarge));
        }
        let written = self.inner.write(buf).map_err(sink_failed)?;
        self.written += written as u64;
        Ok(written)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush().map_err(sink_failed)
    }
}

fn sink_failed(error: io::Error) -> io::Error {
    if error.kind() == io::ErrorKind::Interrupted {
        error
    } else {
        io::Error::other(SinkFailed(error))
    }
}

pub(crate) struct PdfWriter<W: Write> {
    out: Counted<W>,
    offsets: Vec<Option<u64>>,
}

impl<W: Write> PdfWriter<W> {
    pub(crate) fn new(out: W) -> io::Result<Self> {
        let mut writer = PdfWriter {
            out: Counted {
                inner: out,
                written: 0,
            },
            offsets: Vec::new(),
        };
        writer.out.write_all(HEADER)?;
        Ok(writer)
    }

    pub(crate) fn reserve(&mut self) -> ObjectId {
        self.offsets.push(None);
        ObjectId(self.offsets.len())
    }

    fn begin(&mut self, id: ObjectId) -> io::Result<()> {
        self.offsets[id.0 - 1] = Some(self.out.written);
        writeln!(self.out, "{} 0 obj", id.0)
    }

    pub(crate) fn object(&mut self, id: ObjectId, body: &str) -> io::Result<()> {
        self.begin(id)?;
        write!(self.out, "{body}\nendobj\n")
    }

    pub(crate) fn stream(
        &mut self,
        id: ObjectId,
        dictionary: &str,
        filter: Filter,
        body: impl FnOnce(&mut dyn Write) -> io::Result<()>,
    ) -> io::Result<()> {
        let length = self.reserve();
        self.begin(id)?;
        let filter_entry = match filter {
            Filter::Stored => "",
            Filter::Flate => " /Filter /FlateDecode",
        };
        write!(
            self.out,
            "<< {dictionary}{filter_entry} /Length {length} >>\nstream\n"
        )?;
        let start = self.out.written;
        match filter {
            Filter::Stored => body(&mut self.out)?,
            Filter::Flate => {
                let mut encoder = ZlibEncoder::new(&mut self.out, Compression::default());
                body(&mut encoder)?;
                encoder.finish()?;
            }
        }
        let size = self.out.written - start;
        self.out.write_all(b"\nendstream\nendobj\n")?;
        self.object(length, &size.to_string())
    }

    pub(crate) fn finish(self, root: ObjectId) -> io::Result<W> {
        self.finish_with_info(root, None)
    }

    pub(crate) fn finish_with_info(
        mut self,
        root: ObjectId,
        info: Option<ObjectId>,
    ) -> io::Result<W> {
        let info = info.map_or_else(String::new, |id| format!(" /Info {id}"));
        let xref = self.out.written;
        let size = self.offsets.len() + 1;
        write!(self.out, "xref\n0 {size}\n0000000000 65535 f \n")?;
        for (index, offset) in self.offsets.iter().enumerate() {
            let offset = offset.ok_or_else(|| {
                crate::error::in_house_io(
                    io::ErrorKind::Other,
                    format!("PDF object {} was reserved but never written", index + 1),
                )
            })?;
            writeln!(self.out, "{offset:010} 00000 n ")?;
        }
        write!(
            self.out,
            "trailer\n<< /Size {size} /Root {root}{info} >>\nstartxref\n{xref}\n%%EOF\n"
        )?;
        self.out.flush()?;
        Ok(self.out.inner)
    }
}

pub(crate) fn real(value: f64) -> String {
    let scaled = value.abs() * 10_000.0;
    let text = if scaled < 1e12 && scaled.fract() != 0.5 {
        let digits = scaled.round() as u64;
        let sign = if value < 0.0 { "-" } else { "" };
        format!("{sign}{}.{:04}", digits / 10_000, digits % 10_000)
    } else {
        format!("{value:.4}")
    };
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" {
        "0".to_string()
    } else {
        text.to_string()
    }
}

#[cfg(test)]
mod tests;
