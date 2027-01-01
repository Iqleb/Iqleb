use std::io::Write;
use std::path::Path;

use flate2::write::GzEncoder;
use iqleb_core::archive::{
    detect, open_reader, repack, writer, ArchiveError, ArchiveFormat, ArchiveLimits,
    ArchiveOptions, ArchiveReport, ArchiveRequest, Entry, EntryKind, EntryReader, ReadError,
};
use iqleb_core::ConversionCancellation;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime};

pub const MTIME: i64 = 1_600_000_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    pub entry: Entry,
    pub body: Vec<u8>,
}

pub fn read_all(path: &Path, format: ArchiveFormat) -> Result<Vec<Listed>, ReadError> {
    let mut reader = open_reader(format, path)?;
    let mut listed = Vec::new();
    while let Some(entry) = reader.next_entry()? {
        let mut body = Vec::new();
        if entry.has_body() {
            let mut buf = vec![0_u8; 4096];
            loop {
                let read = reader.read_body(&mut buf)?;
                if read == 0 {
                    break;
                }
                body.extend_from_slice(&buf[..read]);
            }
        }
        listed.push(Listed { entry, body });
    }
    Ok(listed)
}

pub fn list(path: &Path) -> Vec<Listed> {
    let format = detect(path).unwrap().expect("an archive");
    read_all(path, format).unwrap()
}

pub fn names(listed: &[Listed]) -> Vec<String> {
    listed
        .iter()
        .map(|item| String::from_utf8_lossy(&item.entry.name).into_owned())
        .collect()
}

pub fn convert(
    input: &Path,
    output: &Path,
    to: ArchiveFormat,
    options: &ArchiveOptions,
) -> Result<ArchiveReport, Failure> {
    let from = detect(input).unwrap().expect("an archive");
    convert_as(input, from, output, to, options)
}

#[track_caller]
pub fn converted(input: &Path, output: &Path, to: ArchiveFormat) -> ArchiveReport {
    convert(input, output, to, &ArchiveOptions::default()).unwrap()
}

#[track_caller]
pub fn failure_of(input: &Path, output: &Path, to: ArchiveFormat) -> Failure {
    convert(input, output, to, &ArchiveOptions::default()).unwrap_err()
}

pub fn convert_as(
    input: &Path,
    from: ArchiveFormat,
    output: &Path,
    to: ArchiveFormat,
    options: &ArchiveOptions,
) -> Result<ArchiveReport, Failure> {
    let mut reader = open_reader(from, input).map_err(|error| Failure {
        kind: "open".to_string(),
        message: error.to_string(),
    })?;
    let mut target = writer(to).expect("a writable format");
    let cancellation = ConversionCancellation::new();
    let limits = ArchiveLimits::default();
    let request = ArchiveRequest::new(input, output, options, &limits, &cancellation);
    repack(&request, &mut reader, &mut target, |_| {}).map_err(|error: ArchiveError| Failure {
        kind: error.kind().to_string(),
        message: error.to_string(),
    })
}

#[derive(Debug)]
pub struct Failure {
    pub kind: String,
    pub message: String,
}

pub const FORMATS: [(ArchiveFormat, &str); 3] = [
    (ArchiveFormat::Zip, "zip"),
    (ArchiveFormat::Tar, "tar"),
    (ArchiveFormat::TarGz, "tar.gz"),
];

pub fn options_for(from: ArchiveFormat, to: ArchiveFormat) -> ArchiveOptions {
    if from == to {
        level(9)
    } else {
        ArchiveOptions::default()
    }
}

pub fn level(level: u32) -> ArchiveOptions {
    ArchiveOptions {
        level: Some(level),
        fail_on_loss: false,
    }
}

pub fn zip_options(method: CompressionMethod) -> SimpleFileOptions {
    SimpleFileOptions::default()
        .compression_method(method)
        .unix_permissions(0o640)
        .system(zip::System::Unix)
        .last_modified_time(DateTime::from_date_and_time(2020, 9, 13, 12, 26, 40).unwrap())
}

pub fn sample_zip(path: &Path) {
    let mut zip = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
    zip.add_directory("docs/", zip_options(CompressionMethod::Stored))
        .unwrap();
    zip.start_file("docs/readme.txt", zip_options(CompressionMethod::Deflated))
        .unwrap();
    zip.write_all(&b"hello archive\n".repeat(500)).unwrap();
    zip.start_file("stored.bin", zip_options(CompressionMethod::Stored))
        .unwrap();
    zip.write_all(&(0..=255).collect::<Vec<u8>>()).unwrap();
    zip.start_file("caf\u{e9}.txt", zip_options(CompressionMethod::Deflated))
        .unwrap();
    zip.write_all(b"nfc").unwrap();
    zip.start_file("cafe\u{301}.txt", zip_options(CompressionMethod::Deflated))
        .unwrap();
    zip.write_all(b"nfd").unwrap();
    zip.start_file("empty", zip_options(CompressionMethod::Deflated))
        .unwrap();
    zip.add_symlink(
        "link",
        "docs/readme.txt",
        zip_options(CompressionMethod::Stored),
    )
    .unwrap();
    zip.finish().unwrap();
}

pub fn sample_bodies() -> Vec<(&'static str, Vec<u8>)> {
    vec![
        ("docs/readme.txt", b"hello archive\n".repeat(500)),
        ("stored.bin", (0..=255).collect()),
        ("caf\u{e9}.txt", b"nfc".to_vec()),
        ("cafe\u{301}.txt", b"nfd".to_vec()),
        ("empty", Vec::new()),
    ]
}

pub fn patch(path: &Path, edit: impl FnOnce(&mut Vec<u8>)) {
    let mut bytes = std::fs::read(path).unwrap();
    edit(&mut bytes);
    std::fs::write(path, bytes).unwrap();
}

pub fn find_all(bytes: &[u8], needle: &[u8]) -> Vec<usize> {
    bytes
        .windows(needle.len())
        .enumerate()
        .filter(|(_, window)| *window == needle)
        .map(|(at, _)| at)
        .collect()
}

pub const LOCAL: &[u8] = b"PK\x03\x04";
pub const CENTRAL: &[u8] = b"PK\x01\x02";
pub const EOCD: &[u8] = b"PK\x05\x06";

#[derive(Default)]
pub struct Tar {
    pub bytes: Vec<u8>,
}

pub struct Header<'a> {
    pub name: &'a [u8],
    pub flag: u8,
    pub size: u64,
    pub link: &'a [u8],
    pub mode: u32,
    pub mtime: i64,
    pub gnu: bool,
}

impl<'a> Header<'a> {
    pub fn new(name: &'a [u8], flag: u8, size: u64) -> Self {
        Self {
            name,
            flag,
            size,
            link: b"",
            mode: 0o640,
            mtime: MTIME,
            gnu: false,
        }
    }

    pub fn block(&self) -> [u8; 512] {
        let mut block = [0_u8; 512];
        block[..self.name.len()].copy_from_slice(self.name);
        octal(&mut block[100..108], u64::from(self.mode));
        octal(&mut block[108..116], 1000);
        octal(&mut block[116..124], 100);
        octal(&mut block[124..136], self.size);
        octal(&mut block[136..148], self.mtime as u64);
        block[156] = self.flag;
        block[157..157 + self.link.len()].copy_from_slice(self.link);
        if self.gnu {
            block[257..265].copy_from_slice(b"ustar  \0");
        } else {
            block[257..263].copy_from_slice(b"ustar\0");
            block[263..265].copy_from_slice(b"00");
        }
        reseal(&mut block);
        block
    }
}

pub fn reseal(block: &mut [u8]) {
    block[148..156].fill(b' ');
    let sum: u64 = block.iter().map(|byte| u64::from(*byte)).sum();
    block[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
}

fn octal(field: &mut [u8], value: u64) {
    let digits = field.len() - 1;
    field[..digits].copy_from_slice(format!("{value:0digits$o}").as_bytes());
}

impl Tar {
    pub fn raw(&mut self, header: Header<'_>, body: &[u8]) -> &mut Self {
        self.bytes.extend_from_slice(&header.block());
        self.bytes.extend_from_slice(body);
        let pad = (512 - body.len() % 512) % 512;
        self.bytes.extend(std::iter::repeat_n(0, pad));
        self
    }

    pub fn file(&mut self, name: &str, body: &[u8]) -> &mut Self {
        self.raw(Header::new(name.as_bytes(), b'0', body.len() as u64), body)
    }

    pub fn entry(&mut self, name: &str, flag: u8, link: &str) -> &mut Self {
        let mut header = Header::new(name.as_bytes(), flag, 0);
        header.link = link.as_bytes();
        self.raw(header, &[])
    }

    pub fn pax(&mut self, records: &[(&str, &[u8])]) -> &mut Self {
        let mut data = Vec::new();
        for (key, value) in records {
            let base = key.len() + value.len() + 3;
            let mut len = base + 1;
            while base + len.to_string().len() != len {
                len = base + len.to_string().len();
            }
            data.extend_from_slice(format!("{len} {key}=").as_bytes());
            data.extend_from_slice(value);
            data.push(b'\n');
        }
        self.raw(
            Header::new(b"././@PaxHeader", b'x', data.len() as u64),
            &data,
        )
    }

    pub fn gnu_long(&mut self, flag: u8, value: &[u8]) -> &mut Self {
        let mut data = value.to_vec();
        data.push(0);
        let mut header = Header::new(b"././@LongLink", flag, data.len() as u64);
        header.gnu = true;
        self.raw(header, &data)
    }

    pub fn finish(&mut self) -> Vec<u8> {
        let mut bytes = std::mem::take(&mut self.bytes);
        bytes.extend(std::iter::repeat_n(0, 1024));
        bytes
    }
}

pub fn gzip(bytes: &[u8]) -> Vec<u8> {
    let mut encoder = GzEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(bytes).unwrap();
    encoder.finish().unwrap()
}

pub fn file_bodies(listed: &[Listed]) -> Vec<(String, Vec<u8>)> {
    listed
        .iter()
        .filter(|item| matches!(item.entry.kind, EntryKind::File))
        .map(|item| {
            (
                String::from_utf8_lossy(&item.entry.name).into_owned(),
                item.body.clone(),
            )
        })
        .collect()
}
