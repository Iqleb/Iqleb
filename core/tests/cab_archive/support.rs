use std::path::{Path, PathBuf};

use iqleb_core::archive::{
    detect, open_reader, repack, writer, ArchiveError, ArchiveFormat, ArchiveLimits,
    ArchiveOptions, ArchiveReport, ArchiveRequest, Entry, EntryReader, ReadError,
};
use iqleb_core::ConversionCancellation;

pub fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("cab")
        .join(name)
}

pub fn sample_text() -> Vec<u8> {
    (0..6000)
        .flat_map(|i| format!("line {i} of the cabinet fixture text\n").into_bytes())
        .collect()
}

pub fn sample_binary() -> Vec<u8> {
    (0..40_000_u64)
        .map(|i| (((i * i * 7 + i * 13) >> 3) & 255) as u8)
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    pub entry: Entry,
    pub body: Vec<u8>,
}

pub fn read_all(path: &Path) -> Result<Vec<Listed>, ReadError> {
    read_as(path, ArchiveFormat::Cab)
}

pub fn list_output(path: &Path) -> Vec<Listed> {
    read_as(path, detect(path).unwrap().expect("an archive")).unwrap()
}

fn read_as(path: &Path, format: ArchiveFormat) -> Result<Vec<Listed>, ReadError> {
    let mut reader = open_reader(format, path)?;
    let mut listed = Vec::new();
    while let Some(entry) = reader.next_entry()? {
        let mut body = Vec::new();
        let mut buf = vec![0_u8; 4096];
        loop {
            let read = reader.read_body(&mut buf)?;
            if read == 0 {
                break;
            }
            body.extend_from_slice(&buf[..read]);
        }
        listed.push(Listed { entry, body });
    }
    Ok(listed)
}

pub fn damaged(bytes: &[u8]) -> String {
    let dir = tempfile::tempdir().unwrap();
    match read_all(&write(dir.path(), "in.cab", bytes)) {
        Err(ReadError::Damaged(message)) => message,
        other => panic!("{other:?}"),
    }
}

#[derive(Debug)]
pub struct Failure {
    pub kind: String,
    pub message: String,
}

pub fn repack_to(input: &Path, output: &Path, to: ArchiveFormat) -> Result<ArchiveReport, Failure> {
    let mut reader = open_reader(ArchiveFormat::Cab, input).map_err(|error| Failure {
        kind: match &error {
            ReadError::Refused(refusal) => refusal.kind().to_string(),
            _ => "read".to_string(),
        },
        message: error.to_string(),
    })?;
    let mut target = writer(to).expect("a writable format");
    let cancellation = ConversionCancellation::new();
    let limits = ArchiveLimits::default();
    let options = ArchiveOptions::default();
    let request = ArchiveRequest::new(input, output, &options, &limits, &cancellation);
    repack(&request, &mut reader, &mut target, |_| {}).map_err(|error: ArchiveError| Failure {
        kind: error.kind().to_string(),
        message: error.to_string(),
    })
}

pub fn detected(path: &Path) -> Option<ArchiveFormat> {
    detect(path).unwrap()
}

pub struct CabFile {
    pub name: &'static str,
    pub folder: u16,
    pub offset: u32,
    pub size: u32,
}

pub struct CabBuilder {
    pub flags: u16,
    pub compression: u16,
    pub files: Vec<CabFile>,
    pub blocks: Vec<Vec<u8>>,
    pub checksum: bool,
    pub folder_count: u16,
}

impl CabBuilder {
    pub fn stored(files: Vec<CabFile>, data: &[u8]) -> Self {
        Self {
            flags: 0,
            compression: 0,
            files,
            blocks: data.chunks(0x8000).map(<[u8]>::to_vec).collect(),
            checksum: true,
            folder_count: 1,
        }
    }

    pub fn build(&self) -> Vec<u8> {
        let mut names = Vec::new();
        for file in &self.files {
            names.extend_from_slice(file.name.as_bytes());
            names.push(0);
        }
        let labels: &[u8] = if self.flags & 3 == 0 {
            &[]
        } else {
            b"other.cab\0disk\0"
        };
        let files_at = 36 + labels.len() + 8 * usize::from(self.folder_count);
        let data_at = files_at + 16 * self.files.len() + names.len();
        let mut out = Vec::new();
        out.extend_from_slice(b"MSCF\0\0\0\0");
        out.extend_from_slice(&[0; 8]);
        out.extend_from_slice(&(files_at as u32).to_le_bytes());
        out.extend_from_slice(&[0; 4]);
        out.extend_from_slice(&[3, 1]);
        out.extend_from_slice(&self.folder_count.to_le_bytes());
        out.extend_from_slice(&(self.files.len() as u16).to_le_bytes());
        out.extend_from_slice(&self.flags.to_le_bytes());
        out.extend_from_slice(&[0; 4]);
        out.extend_from_slice(labels);
        for _ in 0..self.folder_count {
            out.extend_from_slice(&(data_at as u32).to_le_bytes());
            out.extend_from_slice(&(self.blocks.len() as u16).to_le_bytes());
            out.extend_from_slice(&self.compression.to_le_bytes());
        }
        let mut file_names = names.as_slice();
        for file in &self.files {
            out.extend_from_slice(&file.size.to_le_bytes());
            out.extend_from_slice(&file.offset.to_le_bytes());
            out.extend_from_slice(&file.folder.to_le_bytes());
            out.extend_from_slice(&[0x21, 0, 0, 0, 0x20, 0]);
            let end = file_names.iter().position(|b| *b == 0).unwrap_or(0) + 1;
            out.extend_from_slice(&file_names[..end]);
            file_names = &file_names[end..];
        }
        for block in &self.blocks {
            let lengths = [
                (block.len() as u16).to_le_bytes(),
                (block.len() as u16).to_le_bytes(),
            ]
            .concat();
            let sum = if self.checksum {
                checksum(block, checksum(&lengths, 0))
            } else {
                0
            };
            out.extend_from_slice(&sum.to_le_bytes());
            out.extend_from_slice(&lengths);
            out.extend_from_slice(block);
        }
        let total = out.len() as u32;
        out[8..12].copy_from_slice(&total.to_le_bytes());
        out
    }
}

pub fn checksum(bytes: &[u8], seed: u32) -> u32 {
    let (chunks, tail) = bytes.as_chunks::<4>();
    let mut sum = seed;
    for chunk in chunks {
        sum ^= u32::from_le_bytes(*chunk);
    }
    let mut last = 0_u32;
    for (index, byte) in tail.iter().enumerate() {
        last |= u32::from(*byte) << (8 * (tail.len() - 1 - index));
    }
    sum ^ last
}

pub fn write(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, bytes).unwrap();
    path
}
