use std::cell::RefCell;
use std::collections::VecDeque;
use std::io::{self, Read, Seek, SeekFrom};
use std::rc::Rc;

use image::{Frame, ImageResult, RgbaImage};

mod wide;

pub(super) use wide::Wide;

const DISPOSE_NONE: u8 = 0;
const DISPOSE_PREVIOUS: u8 = 2;
const BLEND_SOURCE: u8 = 0;
const SIGNATURE_LEN: u64 = 8;
const FRAME_CONTROL_LEN: usize = 26;

#[derive(Clone, Copy)]
pub(super) struct Control {
    x: u32,
    y: u32,
    width: u32,
    height: u32,
    dispose: u8,
    blend: u8,
}

pub(super) type Controls = Rc<RefCell<VecDeque<Control>>>;

pub(super) struct Rewriting<R> {
    inner: R,
    controls: Controls,
    head: [u8; 8],
    head_len: usize,
    left: u64,
    at: usize,
    original: [u8; FRAME_CONTROL_LEN],
    patched: [u8; FRAME_CONTROL_LEN],
    crc_delta: u32,
}

impl Control {
    fn parse(data: &[u8; FRAME_CONTROL_LEN]) -> Control {
        let field = |from: usize| u32::from_be_bytes(data[from..from + 4].try_into().unwrap());
        Control {
            width: field(4),
            height: field(8),
            x: field(12),
            y: field(16),
            dispose: data[24],
            blend: data[25],
        }
    }
}

impl<R> Rewriting<R> {
    pub(super) fn new(inner: R, controls: Controls) -> Self {
        Rewriting {
            inner,
            controls,
            head: [0; 8],
            head_len: 8,
            left: SIGNATURE_LEN,
            at: 0,
            original: [0; FRAME_CONTROL_LEN],
            patched: [0; FRAME_CONTROL_LEN],
            crc_delta: 0,
        }
    }

    fn is_frame_control(&self) -> bool {
        self.head[..4] == (FRAME_CONTROL_LEN as u32).to_be_bytes() && &self.head[4..] == b"fcTL"
    }

    fn rewrite(&mut self, byte: &mut u8) {
        let at = self.at;
        self.at += 1;
        if at >= FRAME_CONTROL_LEN {
            *byte ^= self.crc_delta.to_be_bytes()[at - FRAME_CONTROL_LEN];
            return;
        }
        self.original[at] = *byte;
        if (at == 24 && *byte <= DISPOSE_PREVIOUS) || (at == 25 && *byte <= 1) {
            *byte = 0;
        }
        self.patched[at] = *byte;
        if at == FRAME_CONTROL_LEN - 1 {
            self.crc_delta = crc32(b"fcTL", &self.original) ^ crc32(b"fcTL", &self.patched);
            self.controls
                .borrow_mut()
                .push_back(Control::parse(&self.original));
        }
    }
}

fn crc32(name: &[u8; 4], data: &[u8]) -> u32 {
    crate::png_exif::crc32(&[name.as_slice(), data].concat())
}

impl<R: Read> Read for Rewriting<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let read = self.inner.read(buf)?;
        let mut i = 0;
        while i < read {
            if self.head_len < 8 {
                self.head[self.head_len] = buf[i];
                self.head_len += 1;
                i += 1;
                if self.head_len == 8 {
                    self.left =
                        u64::from(u32::from_be_bytes(self.head[..4].try_into().unwrap())) + 4;
                    self.at = 0;
                }
                continue;
            }
            let run = self.left.min((read - i) as u64) as usize;
            if self.is_frame_control() {
                for byte in &mut buf[i..i + run] {
                    self.rewrite(byte);
                }
            }
            self.left -= run as u64;
            i += run;
            if self.left == 0 {
                self.head_len = 0;
            }
        }
        Ok(read)
    }
}

impl<R: Seek> Seek for Rewriting<R> {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        self.inner.seek(pos)
    }
}

pub(super) struct Frames<I> {
    frames: I,
    controls: Controls,
    size: (u32, u32),
    canvas: Option<RgbaImage>,
}

fn blend_over(backdrop: &mut [u8], source: &[u8]) {
    let [source_alpha, backdrop_alpha] = [u32::from(source[3]), u32::from(backdrop[3])];
    if backdrop_alpha == 0 {
        backdrop.copy_from_slice(source);
        return;
    }
    let alpha = 255 * source_alpha + backdrop_alpha * (255 - source_alpha);
    if alpha == 0 {
        return;
    }
    for channel in 0..3 {
        let premultiplied = 255 * u32::from(source[channel]) * source_alpha
            + u32::from(backdrop[channel]) * backdrop_alpha * (255 - source_alpha);
        backdrop[channel] = ((premultiplied + alpha / 2) / alpha) as u8;
    }
    backdrop[3] = ((alpha + 127) / 255) as u8;
}

impl<I> Frames<I> {
    pub(super) fn new(frames: I, controls: Controls, size: (u32, u32)) -> Self {
        Frames {
            frames,
            controls,
            size,
            canvas: None,
        }
    }

    fn compose(&mut self, frame: Frame, control: Control) -> Frame {
        let Control {
            x,
            y,
            width,
            height,
            dispose,
            blend,
        } = control;
        let first = self.canvas.is_none();
        let canvas = self
            .canvas
            .get_or_insert_with(|| RgbaImage::new(self.size.0, self.size.1));
        let stride = canvas.width() as usize * 4;
        let packed = frame.buffer().dimensions() != canvas.dimensions();
        let canvas: &mut [u8] = canvas;
        let source: &[u8] = frame.buffer();
        let rows = || {
            (y as usize..(y + height) as usize).map(move |row| {
                let start = row * stride + x as usize * 4;
                start..start + width as usize * 4
            })
        };
        let source_rows = || {
            (0..height as usize).map(move |row| {
                let start = if packed {
                    row * width as usize * 4
                } else {
                    (y as usize + row) * stride + x as usize * 4
                };
                start..start + width as usize * 4
            })
        };
        let saved = (dispose == DISPOSE_PREVIOUS && !first).then(|| {
            let mut saved = Vec::new();
            for row in rows() {
                saved.extend_from_slice(&canvas[row]);
            }
            saved
        });
        for (row, source_row) in rows().zip(source_rows()) {
            let source = &source[source_row];
            if blend == BLEND_SOURCE {
                canvas[row].copy_from_slice(source);
            } else {
                for (pixel, source) in canvas[row]
                    .as_chunks_mut::<4>()
                    .0
                    .iter_mut()
                    .zip(source.as_chunks::<4>().0)
                {
                    blend_over(pixel, source);
                }
            }
        }
        let delay = frame.delay();
        let mut output = if packed {
            RgbaImage::new(self.size.0, self.size.1)
        } else {
            frame.into_buffer()
        };
        output.copy_from_slice(canvas);
        match saved {
            Some(saved) => {
                for (row, saved) in rows().zip(saved.chunks_exact(width as usize * 4)) {
                    canvas[row].copy_from_slice(saved);
                }
            }
            None if dispose != DISPOSE_NONE => {
                for row in rows() {
                    canvas[row].fill(0);
                }
            }
            None => {}
        }
        Frame::from_parts(output, 0, 0, delay)
    }
}

impl<I: Iterator<Item = ImageResult<Frame>>> Iterator for Frames<I> {
    type Item = ImageResult<Frame>;

    fn next(&mut self) -> Option<Self::Item> {
        let frame = match self.frames.next()? {
            Ok(frame) => frame,
            Err(error) => return Some(Err(error)),
        };
        let control = self.controls.borrow_mut().pop_front();
        Some(Ok(match control {
            Some(control) => self.compose(frame, control),
            None => frame,
        }))
    }
}
