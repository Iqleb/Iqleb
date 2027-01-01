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
        .join("iso")
        .join(name)
}

pub fn sample_text() -> Vec<u8> {
    (0..600)
        .flat_map(|i| format!("line {i} of the disc fixture text\n").into_bytes())
        .collect()
}

pub fn sample_binary() -> Vec<u8> {
    (0..5000_u64)
        .map(|i| (((i * i * 7 + i * 13) >> 3) & 255) as u8)
        .collect()
}

pub fn note_text(name: &str) -> String {
    let mut reader = open_reader(ArchiveFormat::Iso, &fixture(name)).unwrap();
    while reader.next_entry().unwrap().is_some() {}
    reader.notes()[0].text()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    pub entry: Entry,
    pub body: Vec<u8>,
}

impl Listed {
    pub fn name(&self) -> String {
        String::from_utf8_lossy(&self.entry.name).into_owned()
    }
}

pub fn read_all(path: &Path) -> Result<Vec<Listed>, ReadError> {
    read_as(path, ArchiveFormat::Iso)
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

pub fn by_name<'a>(listed: &'a [Listed], name: &str) -> &'a Listed {
    listed
        .iter()
        .find(|item| item.name() == name)
        .unwrap_or_else(|| panic!("no entry named {name}"))
}

#[derive(Debug)]
pub struct Failure {
    pub kind: String,
}

pub fn repack_to(input: &Path, output: &Path, to: ArchiveFormat) -> Result<ArchiveReport, Failure> {
    let mut reader = open_reader(ArchiveFormat::Iso, input).map_err(|error| Failure {
        kind: match &error {
            ReadError::Refused(refusal) => refusal.kind().to_string(),
            _ => "read".to_string(),
        },
    })?;
    let mut target = writer(to).expect("a writable format");
    let cancellation = ConversionCancellation::new();
    let limits = ArchiveLimits::default();
    let options = ArchiveOptions::default();
    let request = ArchiveRequest::new(input, output, &options, &limits, &cancellation);
    repack(&request, &mut reader, &mut target, |_| {}).map_err(|error: ArchiveError| Failure {
        kind: error.kind().to_string(),
    })
}

pub fn write(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, bytes).unwrap();
    path
}

pub fn read(bytes: &[u8]) -> Result<Vec<Listed>, ReadError> {
    let dir = tempfile::tempdir().unwrap();
    read_all(&write(dir.path(), "in.iso", bytes))
}

pub struct Node {
    pub name: Vec<u8>,
    pub directory: bool,
    pub lba: u32,
    pub size: u32,
    pub flags: u8,
    pub unit: u8,
}

pub fn dir_record(node: &Node) -> Vec<u8> {
    let mut record = vec![0_u8; 33];
    record[2..6].copy_from_slice(&node.lba.to_le_bytes());
    record[6..10].copy_from_slice(&node.lba.to_be_bytes());
    record[10..14].copy_from_slice(&node.size.to_le_bytes());
    record[14..18].copy_from_slice(&node.size.to_be_bytes());
    record[18..25].copy_from_slice(&[120, 9, 13, 12, 26, 40, 0]);
    record[25] = node.flags | if node.directory { 2 } else { 0 };
    record[26] = node.unit;
    record[28..30].copy_from_slice(&1_u16.to_le_bytes());
    record[32] = node.name.len() as u8;
    record.extend_from_slice(&node.name);
    if node.name.len().is_multiple_of(2) {
        record.push(0);
    }
    record[0] = record.len() as u8;
    record
}

pub fn dot(lba: u32, size: u32, name: u8) -> Vec<u8> {
    dir_record(&Node {
        name: vec![name],
        directory: true,
        lba,
        size,
        flags: 0,
        unit: 0,
    })
}

pub fn with_system_use(mut record: Vec<u8>, system_use: &[u8]) -> Vec<u8> {
    record.extend(system_use);
    record[0] = record.len() as u8;
    record
}

pub fn joliet(name: &str) -> Vec<u8> {
    name.encode_utf16().flat_map(u16::to_be_bytes).collect()
}

pub fn both(value: u32) -> [u8; 8] {
    let mut bytes = [0_u8; 8];
    bytes[..4].copy_from_slice(&value.to_le_bytes());
    bytes[4..].copy_from_slice(&value.to_be_bytes());
    bytes
}

pub struct Image {
    pub sectors: Vec<Vec<u8>>,
}

impl Image {
    pub fn new(root_children: &[Node], root_lba: u32) -> Self {
        let mut sectors = vec![vec![0_u8; 2048]; 18];
        let mut descriptor = vec![0_u8; 2048];
        descriptor[0] = 1;
        descriptor[1..6].copy_from_slice(b"CD001");
        descriptor[6] = 1;
        descriptor[128..130].copy_from_slice(&2048_u16.to_le_bytes());
        descriptor[156..190].copy_from_slice(&dot(root_lba, 2048, 0));
        sectors[16] = descriptor;
        let mut terminator = vec![0_u8; 2048];
        terminator[0] = 255;
        terminator[1..6].copy_from_slice(b"CD001");
        sectors[17] = terminator;
        let mut image = Self { sectors };
        image.directory(root_lba, root_lba, root_children);
        image
    }

    pub fn directory(&mut self, lba: u32, parent: u32, children: &[Node]) {
        let mut sector = Vec::new();
        sector.extend(dot(lba, 2048, 0));
        sector.extend(dot(parent, 2048, 1));
        for child in children {
            sector.extend(dir_record(child));
        }
        sector.resize(2048, 0);
        self.put(lba, sector);
    }

    pub fn put(&mut self, lba: u32, mut sector: Vec<u8>) {
        sector.resize(2048, 0);
        let lba = lba as usize;
        if self.sectors.len() <= lba {
            self.sectors.resize(lba + 1, vec![0_u8; 2048]);
        }
        self.sectors[lba] = sector;
    }

    pub fn bytes(&self) -> Vec<u8> {
        self.sectors.concat()
    }
}

pub fn file(name: &str, lba: u32, size: u32) -> Node {
    Node {
        name: name.as_bytes().to_vec(),
        directory: false,
        lba,
        size,
        flags: 0,
        unit: 0,
    }
}

pub fn folder(name: &str, lba: u32) -> Node {
    Node {
        name: name.as_bytes().to_vec(),
        directory: true,
        lba,
        size: 2048,
        flags: 0,
        unit: 0,
    }
}
