use std::fs::File;
use std::io::{BufRead, BufReader, Error, Read};
use std::path::Path;

use crate::format::InputFormat;

const PNG_START: &[u8; 8] = b"\x89PNG\r\n\x1a\n";

struct Source {
    file: BufReader<File>,
    at: u64,
    end: u64,
}

impl Source {
    fn array<const N: usize>(&mut self) -> Result<[u8; N], String> {
        let mut bytes = [0; N];
        self.file.read_exact(&mut bytes).map_err(told)?;
        self.at += N as u64;
        Ok(bytes)
    }

    fn skip(&mut self, count: u64) -> Result<(), String> {
        if count > self.end - self.at {
            return Err("a part of it runs past its end".to_string());
        }
        self.file.seek_relative(count as i64).map_err(told)?;
        self.at += count;
        Ok(())
    }

    fn expect(&mut self, wanted: &[u8]) -> Result<(), String> {
        for byte in wanted {
            if self.array::<1>()? != [*byte] {
                return Err("it does not start like a file of this format".to_string());
            }
        }
        Ok(())
    }

    fn finish(&self) -> Result<(), String> {
        if self.at == self.end {
            return Ok(());
        }
        Err("it holds more data after its end".to_string())
    }
}

pub(super) fn told(error: Error) -> String {
    match error.kind() {
        std::io::ErrorKind::UnexpectedEof => "it ends early".to_string(),
        _ => error.to_string(),
    }
}

pub(super) fn is_one_whole_file(path: &Path, format: InputFormat) -> Result<(), String> {
    let file = File::open(path).map_err(told)?;
    let end = file.metadata().map_err(told)?.len();
    let mut source = Source {
        file: BufReader::new(file),
        at: 0,
        end,
    };
    match format {
        InputFormat::Png => png(&mut source),
        InputFormat::Jpeg => jpeg(&mut source),
        InputFormat::Webp => webp(&mut source),
        InputFormat::Bmp => {
            source.expect(b"BM")?;
            declared(u64::from(u32::from_le_bytes(source.array()?)), end)
        }
        InputFormat::Tiff => super::tiff::is_one_picture(source.file, end),
        InputFormat::Wav => wav(&mut source),
        InputFormat::Aiff => {
            source.expect(b"FORM")?;
            let size = u32::from_be_bytes(source.array()?);
            declared(u64::from(size) + 8, end)?;
            source.skip(4)?;
            while source.at < end {
                source.skip(4)?;
                let size = u64::from(u32::from_be_bytes(source.array()?));
                source.skip(size + size % 2)?;
            }
            Ok(())
        }
        InputFormat::Flac => source.expect(b"fLaC"),
        InputFormat::Mp3 => match crate::audio::only_frames_and_tags(path) {
            Ok(true) => Ok(()),
            Ok(false) => Err("it holds more than MP3 frames and their tags".to_string()),
            Err(error) => Err(told(error)),
        },
        _ => Ok(()),
    }
}

fn declared(size: u64, end: u64) -> Result<(), String> {
    if size == end {
        return Ok(());
    }
    Err(format!("it declares {size} bytes and has {end}"))
}

fn png(source: &mut Source) -> Result<(), String> {
    source.expect(PNG_START)?;
    loop {
        let size = u64::from(u32::from_be_bytes(source.array()?));
        let kind = source.array::<4>()?;
        source.skip(size + 4)?;
        match &kind {
            b"IEND" => return source.finish(),
            b"acTL" | b"fcTL" | b"fdAT" => {
                return Err("it is an animation instead of one picture".to_string())
            }
            _ => {}
        }
    }
}

fn jpeg(source: &mut Source) -> Result<(), String> {
    source.expect(b"\xff\xd8")?;
    loop {
        source.expect_marker()?;
        let mut kind = 0xff;
        while kind == 0xff {
            [kind] = source.array()?;
        }
        match kind {
            0xd9 => return source.finish(),
            0x00 | 0x01 | 0xd0..=0xd8 => return Err("a marker is out of place".to_string()),
            _ => {}
        }
        let size = u64::from(u16::from_be_bytes(source.array()?));
        source.skip(size.checked_sub(2).ok_or("a segment has no size")?)?;
        if kind == 0xda {
            source.skip_scan()?;
        }
    }
}

impl Source {
    fn expect_marker(&mut self) -> Result<(), String> {
        match self.array::<1>()? {
            [0xff] => Ok(()),
            _ => Err("it holds data between its segments".to_string()),
        }
    }

    fn skip_scan(&mut self) -> Result<(), String> {
        loop {
            let ahead = self.file.fill_buf().map_err(told)?;
            if ahead.is_empty() {
                return Err("it ends early".to_string());
            }
            let marker = ahead.iter().position(|byte| *byte == 0xff);
            let count = marker.unwrap_or(ahead.len());
            self.file.consume(count);
            self.at += count as u64;
            if marker.is_none() {
                continue;
            }
            let [_, next] = self.array::<2>()?;
            if !matches!(next, 0x00 | 0xd0..=0xd7) {
                self.file.seek_relative(-2).map_err(told)?;
                self.at -= 2;
                return Ok(());
            }
        }
    }
}

fn webp(source: &mut Source) -> Result<(), String> {
    source.expect(b"RIFF")?;
    let size = u32::from_le_bytes(source.array()?);
    declared(u64::from(size) + 8, source.end)?;
    source.expect(b"WEBP")?;
    let mut pictures = 0;
    while source.at < source.end {
        let kind = source.array::<4>()?;
        let size = u64::from(u32::from_le_bytes(source.array()?));
        source.skip(size + size % 2)?;
        match &kind {
            b"VP8 " | b"VP8L" => pictures += 1,
            b"ANIM" | b"ANMF" => {
                return Err("it is an animation instead of one picture".to_string())
            }
            _ => {}
        }
    }
    if pictures != 1 {
        return Err(format!("it holds {pictures} pictures instead of one"));
    }
    Ok(())
}

fn wav(source: &mut Source) -> Result<(), String> {
    let kind = source.array::<4>()?;
    let mut size = u64::from(u32::from_le_bytes(source.array()?));
    source.expect(b"WAVE")?;
    let mut long_data = None;
    if matches!(&kind, b"RF64" | b"BW64") {
        source.expect(b"ds64")?;
        let rest = u64::from(u32::from_le_bytes(source.array()?));
        size = u64::from_le_bytes(source.array()?);
        long_data = Some(u64::from_le_bytes(source.array()?));
        source.skip(rest.checked_sub(16).ok_or("a part is too short")?)?;
    }
    declared(size.saturating_add(8), source.end)?;
    while source.at < source.end {
        let kind = source.array::<4>()?;
        let size = match (u32::from_le_bytes(source.array()?), long_data) {
            (u32::MAX, Some(long)) if kind == *b"data" => long,
            (size, _) => u64::from(size),
        };
        source.skip(size.saturating_add(size % 2))?;
    }
    Ok(())
}
