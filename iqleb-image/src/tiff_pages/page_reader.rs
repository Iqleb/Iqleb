use std::io::{self, Read, Seek, SeekFrom};

use super::errors::invalid_header;
use super::ifd::{
    lzw_byte_counts, missing_strip_counts, next_pointer_at, ordered, photometric_value, read_u16,
    trimmed_bits_per_sample,
};
use super::lossless_page::{decoded_page, precision_patch};
use super::page_work::note_read;
use crate::charge::keep_refusal;

pub(super) const LZW_TAIL: u64 = 8;

pub(super) struct TiffPageReader<R> {
    inner: R,
    position: u64,
    length: u64,
    tail: u64,
    padded_counts: Option<(u64, Vec<u8>)>,
    patches: Vec<(u64, Vec<u8>)>,
    overlay: Option<(u64, Vec<u8>)>,
    reversed: Vec<(u64, u64)>,
    ifd_offset: u64,
    little_endian: bool,
    bigtiff: bool,
    as_grey: bool,
}

impl<R: Read + Seek> TiffPageReader<R> {
    pub(super) fn new(
        mut inner: R,
        ifd_offset: u64,
        as_grey: bool,
    ) -> Result<Self, image::ImageError> {
        inner.seek(SeekFrom::Start(0))?;
        let mut header = [0u8; 16];
        inner.read_exact(&mut header[..8])?;

        let little_endian = match &header[..2] {
            b"II" => true,
            b"MM" => false,
            _ => return Err(invalid_header("TIFF byte-order marker is invalid")),
        };
        let bigtiff = match read_u16([header[2], header[3]], little_endian) {
            42 => false,
            43 => {
                inner.read_exact(&mut header[8..16])?;
                if read_u16([header[4], header[5]], little_endian) != 8
                    || read_u16([header[6], header[7]], little_endian) != 0
                {
                    return Err(invalid_header("BigTIFF header layout is invalid"));
                }
                true
            }
            _ => return Err(invalid_header("TIFF version marker is invalid")),
        };
        let length = inner.seek(SeekFrom::End(0))?;
        let overlay = missing_strip_counts(
            &mut inner,
            ifd_offset,
            little_endian,
            bigtiff,
            length,
            as_grey,
        );
        let overlay = keep_refusal(overlay)?;
        note_read(overlay.as_ref().map_or(0, |bytes| bytes.len() as u64));
        let overlay_at = length + 1;
        let page_at = if overlay.is_some() {
            overlay_at
        } else {
            ifd_offset
        };
        let pointer = if bigtiff {
            (8, ordered(&page_at.to_be_bytes(), little_endian))
        } else {
            let offset = u32::try_from(page_at).map_err(|_| {
                invalid_header("a classic TIFF page offset does not fit in 32 bits")
            })?;
            (4, ordered(&offset.to_be_bytes(), little_endian))
        };
        let mut patches = vec![pointer];
        if overlay.is_none() {
            if let Ok(at) = next_pointer_at(&mut inner, ifd_offset, little_endian, bigtiff) {
                patches.push((at, vec![0; if bigtiff { 8 } else { 4 }]));
            }
            let photometric = if as_grey {
                photometric_value(&mut inner, ifd_offset, little_endian, bigtiff)?
            } else {
                None
            };
            if let Some(value) = photometric {
                patches.push((value, ordered(&1u16.to_be_bytes(), little_endian)));
            }
        }
        if let Some(trimmed) = keep_refusal(trimmed_bits_per_sample(
            &mut inner,
            ifd_offset,
            little_endian,
            bigtiff,
        ))? {
            patches.push(trimmed);
        }
        if let Some(wide) = keep_refusal(precision_patch(
            &mut inner,
            ifd_offset,
            little_endian,
            bigtiff,
        ))? {
            patches.push(wide);
        }
        let padded_counts = keep_refusal(lzw_byte_counts(
            &mut inner,
            ifd_offset,
            little_endian,
            bigtiff,
        ))?;

        inner.seek(SeekFrom::Start(0))?;
        Ok(Self {
            inner,
            position: 0,
            length,
            tail: 0,
            padded_counts,
            patches,
            overlay: overlay.map(|bytes| (overlay_at, bytes)),
            reversed: Vec::new(),
            ifd_offset,
            little_endian,
            bigtiff,
            as_grey,
        })
    }

    pub(super) fn with_reversed(mut self, reversed: Vec<(u64, u64)>) -> Self {
        self.reversed = reversed;
        self
    }

    pub(super) fn with_lossless(mut self) -> Result<Self, image::ImageError> {
        if self.overlay.is_some() {
            return Ok(self);
        }
        let decoded = decoded_page(
            &mut self.inner,
            self.ifd_offset,
            self.little_endian,
            self.bigtiff,
            self.length,
            self.as_grey,
        )?;
        self.inner.seek(SeekFrom::Start(0))?;
        if let Some(bytes) = decoded {
            let at = self.length + 1;
            let pointer = if self.bigtiff {
                ordered(&at.to_be_bytes(), self.little_endian)
            } else {
                let at = u32::try_from(at).map_err(|_| {
                    invalid_header("a classic TIFF page offset does not fit in 32 bits")
                })?;
                ordered(&at.to_be_bytes(), self.little_endian)
            };
            self.patches.truncate(1);
            self.patches[0].1 = pointer;
            self.overlay = Some((at, bytes));
        }
        Ok(self)
    }

    pub(super) fn with_lzw_tail(mut self) -> Self {
        if let Some(counts) = self.padded_counts.take() {
            self.patches.push(counts);
            self.tail += LZW_TAIL;
        }
        self
    }
}

impl<R: Read> Read for TiffPageReader<R> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let start = self.position;
        let mut read = self.inner.read(buffer)?;
        if read == 0 && self.position >= self.length {
            read = match &self.overlay {
                Some((at, bytes)) if self.position >= *at => {
                    let rest = bytes
                        .get((self.position - at) as usize..)
                        .unwrap_or_default();
                    let read = rest.len().min(buffer.len());
                    buffer[..read].copy_from_slice(&rest[..read]);
                    read
                }
                _ => {
                    let read = (self.length + self.tail)
                        .saturating_sub(self.position)
                        .min(buffer.len() as u64) as usize;
                    buffer[..read].fill(0xff);
                    read
                }
            };
        }
        self.position = start.saturating_add(read as u64);
        for (from, to) in &self.reversed {
            let from = start.max(*from);
            let to = self.position.min(*to);
            if from < to {
                for byte in &mut buffer[(from - start) as usize..(to - start) as usize] {
                    *byte = byte.reverse_bits();
                }
            }
        }
        for (at, bytes) in &self.patches {
            let from = start.max(*at);
            let to = self.position.min(at + bytes.len() as u64);
            if from < to {
                buffer[(from - start) as usize..(to - start) as usize]
                    .copy_from_slice(&bytes[(from - at) as usize..(to - at) as usize]);
            }
        }
        Ok(read)
    }
}

impl<R: Seek> Seek for TiffPageReader<R> {
    fn seek(&mut self, position: SeekFrom) -> io::Result<u64> {
        let position = self.inner.seek(position)?;
        self.position = position;
        Ok(position)
    }
}
