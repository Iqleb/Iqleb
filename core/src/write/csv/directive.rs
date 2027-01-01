use std::io::Write;

use crate::sniff::parse_sep_directive;

const DIRECTIVE_HEAD: usize = 7;
const BOM: &[u8] = b"\xEF\xBB\xBF";

pub(super) struct DirectiveGuard<'a, W: Write + ?Sized> {
    out: &'a mut W,
    head: Vec<u8>,
    settled: bool,
    delimiter: u8,
    in_bom_field: bool,
}

impl<'a, W: Write + ?Sized> DirectiveGuard<'a, W> {
    pub(super) fn new(out: &'a mut W, delimiter: u8) -> Self {
        Self {
            out,
            head: Vec::with_capacity(DIRECTIVE_HEAD),
            settled: false,
            delimiter,
            in_bom_field: false,
        }
    }

    fn field_end(&self, bytes: &[u8]) -> Option<usize> {
        bytes
            .iter()
            .position(|&b| b == self.delimiter || b == b'\r' || b == b'\n')
    }

    pub(super) fn finish(&mut self) -> std::io::Result<()> {
        self.settle()?;
        if self.in_bom_field {
            self.in_bom_field = false;
            self.out.write_all(b"\"")?;
        }
        Ok(())
    }

    fn settle(&mut self) -> std::io::Result<()> {
        if self.settled {
            return Ok(());
        }
        self.settled = true;
        let head = std::mem::take(&mut self.head);
        if head.starts_with(BOM) {
            self.out.write_all(b"\"")?;
            match self.field_end(&head) {
                Some(end) => {
                    self.out.write_all(&head[..end])?;
                    self.out.write_all(b"\"")?;
                    self.out.write_all(&head[end..])
                }
                None => {
                    self.in_bom_field = true;
                    self.out.write_all(&head)
                }
            }
        } else if let Some(directive) = parse_sep_directive(&head) {
            let quoted = if directive.delimiter == self.delimiter {
                4
            } else {
                5
            };
            self.out.write_all(b"\"")?;
            self.out.write_all(&head[..quoted])?;
            self.out.write_all(b"\"")?;
            self.out.write_all(&head[quoted..])
        } else {
            self.out.write_all(&head)
        }
    }
}

impl<W: Write + ?Sized> Write for DirectiveGuard<'_, W> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        if self.in_bom_field {
            return match self.field_end(buf) {
                Some(end) => {
                    self.in_bom_field = false;
                    self.out.write_all(&buf[..end])?;
                    self.out.write_all(b"\"")?;
                    self.out.write_all(&buf[end..])?;
                    Ok(buf.len())
                }
                None => self.out.write(buf),
            };
        }
        if self.settled {
            return self.out.write(buf);
        }
        let take = buf.len().min(DIRECTIVE_HEAD - self.head.len());
        self.head.extend_from_slice(&buf[..take]);
        if self.head.len() == DIRECTIVE_HEAD {
            self.settle()?;
        }
        Ok(take)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.out.flush()
    }
}
