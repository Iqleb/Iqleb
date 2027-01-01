use std::io::{BufRead, Read};
use std::path::Path;

use super::guard::ExpansionTrip;
use crate::detail::Detail;
use crate::error::IqlebError;

#[derive(Debug, Clone)]
pub(crate) struct Trailing {
    path: String,
    codec: &'static str,
    offset: u64,
}

impl Trailing {
    pub(crate) fn to_error(&self) -> IqlebError {
        IqlebError::InvalidData {
            path: self.path.clone(),
            expected: Detail::name(format!("{} data", self.codec)),
            detail: Detail::read_refused(format!(
                "the file has extra bytes after the end of the compressed data, starting at byte {}",
                self.offset
            )),
        }
    }
}

pub(crate) trait Member<R>: Read + Sized {
    const CODEC: &'static str;
    const LEAD: u8;
    const PEEK: usize;
    fn headed(head: &[u8]) -> bool;
    fn started(&self) -> bool;
    fn start(source: R) -> Self;
    fn finish(self) -> R;
}

impl<R: BufRead> Member<R> for flate2::bufread::GzDecoder<R> {
    const CODEC: &'static str = "gzip";
    const LEAD: u8 = 0x1f;
    const PEEK: usize = 0;
    fn headed(_: &[u8]) -> bool {
        true
    }
    fn started(&self) -> bool {
        self.header().is_some()
    }
    fn start(source: R) -> Self {
        Self::new(source)
    }
    fn finish(self) -> R {
        self.into_inner()
    }
}

impl<R: BufRead> Member<R> for bzip2::bufread::BzDecoder<R> {
    const CODEC: &'static str = "bzip2";
    const LEAD: u8 = b'B';
    const PEEK: usize = 10;
    fn headed(head: &[u8]) -> bool {
        matches!(
            head,
            [b'B', b'Z', b'h', b'1'..=b'9', rest @ ..]
                if rest == [0x31, 0x41, 0x59, 0x26, 0x53, 0x59]
                    || rest == [0x17, 0x72, 0x45, 0x38, 0x50, 0x90]
        )
    }
    fn started(&self) -> bool {
        true
    }
    fn start(source: R) -> Self {
        Self::new(source)
    }
    fn finish(self) -> R {
        self.into_inner()
    }
}

pub(crate) struct Offset<R> {
    inner: R,
    position: u64,
    head: Vec<u8>,
}

impl<R> Offset<R> {
    pub(crate) fn new(inner: R) -> Self {
        Self {
            inner,
            position: 0,
            head: Vec::new(),
        }
    }
}

impl<R: BufRead> Offset<R> {
    fn peek(&mut self, len: usize) -> std::io::Result<&[u8]> {
        while self.head.len() < len {
            let chunk = self.inner.fill_buf()?;
            if chunk.is_empty() {
                break;
            }
            let take = chunk.len().min(len - self.head.len());
            self.head.extend_from_slice(&chunk[..take]);
            self.inner.consume(take);
        }
        Ok(&self.head)
    }
}

impl<R: BufRead> Read for Offset<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.head.is_empty() {
            let n = self.inner.read(buf)?;
            self.position += n as u64;
            return Ok(n);
        }
        let n = self.head.len().min(buf.len());
        buf[..n].copy_from_slice(&self.head[..n]);
        self.consume(n);
        Ok(n)
    }
}

impl<R: BufRead> BufRead for Offset<R> {
    fn fill_buf(&mut self) -> std::io::Result<&[u8]> {
        if self.head.is_empty() {
            self.inner.fill_buf()
        } else {
            Ok(&self.head)
        }
    }

    fn consume(&mut self, amt: usize) {
        self.position += amt as u64;
        if self.head.is_empty() {
            self.inner.consume(amt);
        } else {
            self.head.drain(..amt);
        }
    }
}

enum Stage<R, D> {
    Reading(D),
    Between(R),
    Done,
}

pub(crate) struct Members<R, D> {
    stage: Stage<Offset<R>, D>,
    path: String,
    trip: ExpansionTrip,
    resumed_at: Option<u64>,
}

impl<R: BufRead, D: Member<Offset<R>>> Members<R, D> {
    pub(crate) fn new(source: R, path: &Path, trip: ExpansionTrip) -> Self {
        Self {
            stage: Stage::Reading(D::start(Offset::new(source))),
            path: path.display().to_string(),
            trip,
            resumed_at: None,
        }
    }

    fn refuse(&self, offset: u64) -> std::io::Error {
        let trailing = Trailing {
            path: self.path.clone(),
            codec: D::CODEC,
            offset,
        };
        let error = std::io::Error::new(std::io::ErrorKind::InvalidData, trailing.to_error());
        self.trip.record_trailing(trailing);
        error
    }

    fn between(&mut self, mut source: Offset<R>) -> std::io::Result<Stage<Offset<R>, D>> {
        let offset = source.position;
        let Some(&first) = source.fill_buf()?.first() else {
            return Ok(Stage::Done);
        };
        if first == D::LEAD && D::headed(source.peek(D::PEEK)?) {
            self.resumed_at = Some(offset);
            return Ok(Stage::Reading(D::start(source)));
        }
        loop {
            let chunk = source.fill_buf()?;
            if chunk.is_empty() {
                return Ok(Stage::Done);
            }
            if chunk.iter().any(|&b| b != 0) {
                return Err(self.refuse(offset));
            }
            let len = chunk.len();
            source.consume(len);
        }
    }
}

impl<R: BufRead, D: Member<Offset<R>>> Read for Members<R, D> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        loop {
            match std::mem::replace(&mut self.stage, Stage::Done) {
                Stage::Reading(mut member) => {
                    let read = member.read(buf);
                    if let (Err(_), Some(offset)) = (&read, self.resumed_at) {
                        if !member.started() {
                            return Err(self.refuse(offset));
                        }
                    }
                    if !matches!(read, Ok(0)) || buf.is_empty() {
                        self.stage = Stage::Reading(member);
                        return read;
                    }
                    self.stage = Stage::Between(member.finish());
                }
                Stage::Between(source) => self.stage = self.between(source)?,
                Stage::Done => return Ok(0),
            }
        }
    }
}
