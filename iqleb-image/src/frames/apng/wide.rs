use std::io::{Cursor, Read};

use image::error::DecodingError;
use image::{Delay, DynamicImage, Frame, ImageError, ImageFormat, ImageResult, RgbaImage};

use crate::charge::charged_read_to_end;
use crate::png_decoder::PngDecoder;

use super::{crc32, Control, Controls, FRAME_CONTROL_LEN};

const SIGNATURE: &[u8; 8] = b"\x89PNG\r\n\x1a\n";

pub(in crate::frames) struct Wide<R> {
    reader: R,
    controls: Controls,
    header: [u8; 13],
    palette: Option<Vec<u8>>,
    transparency: Option<Vec<u8>>,
    remaining: u32,
    sequence: u32,
    current: Option<([u8; FRAME_CONTROL_LEN], Vec<u8>)>,
}

fn corrupt(reason: &str) -> ImageError {
    ImageError::Decoding(DecodingError::new(
        ImageFormat::Png.into(),
        reason.to_owned(),
    ))
}

fn be(data: &[u8], from: usize) -> u32 {
    u32::from_be_bytes(data[from..from + 4].try_into().unwrap())
}

fn png_chunk(name: &[u8; 4], data: &[u8]) -> Vec<u8> {
    [
        &(data.len() as u32).to_be_bytes()[..],
        name,
        data,
        &crc32(name, data).to_be_bytes(),
    ]
    .concat()
}

impl<R: Read> Wide<R> {
    pub(in crate::frames) fn new(mut reader: R, controls: Controls) -> ImageResult<Self> {
        let mut signature = [0; 8];
        reader.read_exact(&mut signature)?;
        if &signature != SIGNATURE {
            return Err(corrupt("missing PNG signature"));
        }
        Ok(Wide {
            reader,
            controls,
            header: [0; 13],
            palette: None,
            transparency: None,
            remaining: u32::MAX,
            sequence: 0,
            current: None,
        })
    }

    fn chunk(&mut self) -> ImageResult<([u8; 4], Vec<u8>)> {
        let mut head = [0; 8];
        self.reader.read_exact(&mut head)?;
        let length = u64::from(be(&head, 0));
        let name: [u8; 4] = head[4..].try_into().unwrap();
        let data = charged_read_to_end(&mut self.reader, "APNG chunk", length)?;
        let mut crc = [0; 4];
        self.reader.read_exact(&mut crc)?;
        if data.len() as u64 != length || u32::from_be_bytes(crc) != crc32(&name, &data) {
            return Err(corrupt("chunk checksum mismatch"));
        }
        Ok((name, data))
    }

    fn next_sequence(&mut self, found: u32) -> ImageResult<()> {
        if found != self.sequence {
            return Err(corrupt("animation chunks out of sequence"));
        }
        self.sequence += 1;
        Ok(())
    }

    fn decode(&self, control: &[u8; FRAME_CONTROL_LEN], data: &[u8]) -> ImageResult<Frame> {
        let Control {
            width,
            height,
            x,
            y,
            ..
        } = Control::parse(control);
        let (canvas_width, canvas_height) = (be(&self.header, 0), be(&self.header, 4));
        let fits = |offset: u32, extent: u32, canvas: u32| {
            extent > 0 && offset.checked_add(extent).is_some_and(|end| end <= canvas)
        };
        if !fits(x, width, canvas_width) || !fits(y, height, canvas_height) {
            return Err(corrupt("animation frame lies outside the canvas"));
        }
        let header = [
            &width.to_be_bytes()[..],
            &height.to_be_bytes(),
            &self.header[8..],
        ]
        .concat();
        let mut png = SIGNATURE.to_vec();
        png.extend(png_chunk(b"IHDR", &header));
        if let Some(palette) = &self.palette {
            png.extend(png_chunk(b"PLTE", palette));
        }
        if let Some(transparency) = &self.transparency {
            png.extend(png_chunk(b"tRNS", transparency));
        }
        png.extend(png_chunk(b"IDAT", data));
        png.extend(png_chunk(b"IEND", &[]));
        let decoder = PngDecoder::with_limits(
            Cursor::new(png),
            crate::guard::decode_limits_for(crate::guard::Decoding::Frames(
                image::ImageFormat::Png,
            )),
        )?;
        let samples = DynamicImage::from_decoder(decoder)?.into_rgba16();
        let pixels = samples.as_raw().iter().map(|sample| (sample >> 8) as u8);
        let buffer = RgbaImage::from_raw(width, height, pixels.collect()).unwrap();
        let denominator = match u32::from(u16::from_be_bytes([control[22], control[23]])) {
            0 => 100,
            denominator => denominator,
        };
        let numerator = u32::from(u16::from_be_bytes([control[20], control[21]])) * 1000;
        let delay = Delay::from_numer_denom_ms(numerator, denominator);
        self.controls
            .borrow_mut()
            .push_back(Control::parse(control));
        Ok(Frame::from_parts(buffer, 0, 0, delay))
    }

    fn next_frame(&mut self) -> ImageResult<Option<Frame>> {
        if self.remaining == 0 {
            return Ok(None);
        }
        loop {
            let (name, data) = self.chunk()?;
            let finished = match &name {
                b"IHDR" => {
                    self.header = data.try_into().map_err(|_| corrupt("bad IHDR length"))?;
                    None
                }
                b"acTL" if data.len() == 8 => {
                    self.remaining = be(&data, 0);
                    None
                }
                b"PLTE" => {
                    self.palette = Some(data);
                    None
                }
                b"tRNS" => {
                    self.transparency = Some(data);
                    None
                }
                b"fcTL" if data.len() == FRAME_CONTROL_LEN => {
                    self.next_sequence(be(&data, 0))?;
                    let control = data.try_into().unwrap();
                    self.current.replace((control, Vec::new()))
                }
                b"IDAT" => {
                    if let Some((_, frame)) = &mut self.current {
                        frame.extend(data);
                    }
                    None
                }
                b"fdAT" if data.len() >= 4 => {
                    self.next_sequence(be(&data, 0))?;
                    let (_, frame) = self
                        .current
                        .as_mut()
                        .ok_or_else(|| corrupt("fdAT before fcTL"))?;
                    frame.extend(&data[4..]);
                    None
                }
                b"acTL" | b"fcTL" | b"fdAT" => return Err(corrupt("bad animation chunk length")),
                b"IEND" => match self.current.take() {
                    Some(last) => Some(last),
                    None => return Ok(None),
                },
                _ => None,
            };
            if let Some((control, data)) = finished {
                self.remaining -= 1;
                return self.decode(&control, &data).map(Some);
            }
        }
    }
}

impl<R: Read> Iterator for Wide<R> {
    type Item = ImageResult<Frame>;

    fn next(&mut self) -> Option<Self::Item> {
        let frame = self.next_frame().transpose();
        if matches!(frame, Some(Err(_))) {
            self.remaining = 0;
        }
        frame
    }
}
