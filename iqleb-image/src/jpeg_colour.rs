use std::cell::Cell;
use std::io::{self, BufRead, Read};

use image::DynamicImage;

use crate::jpeg_segments::{self, Marker};

struct Counting<'a, R> {
    inner: &'a mut R,
    count: &'a Cell<u64>,
}

impl<R: Read> Read for Counting<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let read = self.inner.read(buf)?;
        self.count.set(self.count.get() + read as u64);
        Ok(read)
    }
}

impl<R: BufRead> BufRead for Counting<'_, R> {
    fn fill_buf(&mut self) -> io::Result<&[u8]> {
        self.inner.fill_buf()
    }

    fn consume(&mut self, amount: usize) {
        self.count.set(self.count.get() + amount as u64);
        self.inner.consume(amount);
    }
}

#[derive(Default)]
pub(crate) struct ColourMarkers {
    jfif: bool,
    adobe: Option<(u8, u64)>,
    ignored_adobe: Vec<u64>,
    ids: Vec<u8>,
}

impl ColourMarkers {
    pub(crate) fn read(reader: &mut impl BufRead, through_scans: bool) -> Self {
        let count = Cell::new(0);
        let mut markers = Self::default();
        let mut scanned = false;
        let mut counting = Counting {
            inner: reader,
            count: &count,
        };
        let visit = |marker, data: &[u8]| {
            match marker {
                Marker::Other(0xDA) => scanned = true,
                Marker::App(0) if !scanned && data.len() >= 14 && data.starts_with(b"JFIF\0") => {
                    markers.jfif = true;
                }
                Marker::App(14) if data.starts_with(b"Adobe") => {
                    let at = count.get() - data.len() as u64;
                    if scanned || data.len() < 12 {
                        markers.ignored_adobe.push(at);
                    } else if let Some((_, previous)) = markers.adobe.replace((data[11], at + 11)) {
                        markers.ignored_adobe.push(previous - 11);
                    }
                }
                Marker::StartOfFrame(_) if markers.ids.is_empty() => {
                    markers.ids = data
                        .get(6..)
                        .unwrap_or_default()
                        .as_chunks::<3>()
                        .0
                        .iter()
                        .map(|component| component[0])
                        .collect();
                }
                _ => {}
            }
            true
        };
        let _ = if through_scans {
            jpeg_segments::walk_scans(&mut counting, visit)
        } else {
            jpeg_segments::walk(&mut counting, visit)
        };
        markers
    }

    pub(crate) fn ycbcr_decoded_as_rgb(&self) -> bool {
        let rgb_ids = self.ids == b"RGB";
        let decoded_as_rgb = rgb_ids || self.adobe.is_some_and(|(transform, _)| transform == 0);
        let libjpeg_rgb = !self.jfif && self.adobe.map_or(rgb_ids, |(transform, _)| transform == 0);
        self.ids.len() == 3 && decoded_as_rgb && !libjpeg_rgb
    }

    pub(crate) fn lowercase_rgb_ids_without_markers(&self) -> bool {
        self.ids == b"rgb" && !self.jfif && self.adobe.is_none()
    }

    pub(crate) fn adobe_patches(&self) -> Vec<(u64, u8)> {
        let ignored = self.ignored_adobe.iter().map(|at| (*at, b'-'));
        let rewrite = self.adobe.and_then(|(transform, at)| {
            let wanted = match self.ids.len() {
                3 => 1,
                4 => 2,
                _ => return None,
            };
            (transform != 0 && transform != wanted).then_some((at, wanted))
        });
        ignored.chain(rewrite).collect()
    }
}

pub(crate) fn ycbcr_to_rgb(image: &mut DynamicImage) {
    let DynamicImage::ImageRgb8(buffer) = image else {
        return;
    };
    for pixel in buffer.as_chunks_mut::<3>().0 {
        let y = i32::from(pixel[0]);
        let cb = i32::from(pixel[1]) - 128;
        let cr = i32::from(pixel[2]) - 128;
        let channel = |offset: i32| (y + (offset >> 16)).clamp(0, 255) as u8;
        pixel[0] = channel(91881 * cr + 32768);
        pixel[1] = channel(-22554 * cb - 46802 * cr + 32768);
        pixel[2] = channel(116130 * cb + 32768);
    }
}
