use std::io::Write;
use std::path::PathBuf;

pub struct Psd {
    pub large: bool,
    pub channels: u16,
    pub width: u32,
    pub height: u32,
    pub depth: u16,
    pub mode: u16,
    pub colour_data: Vec<u8>,
    pub resources: Vec<u8>,
    pub layers: Vec<u8>,
    pub compression: u16,
    pub data: Vec<u8>,
}

impl Psd {
    pub fn rgb(width: u32, height: u32, planes: &[u8]) -> Self {
        Psd {
            large: false,
            channels: 3,
            width,
            height,
            depth: 8,
            mode: 3,
            colour_data: Vec::new(),
            resources: Vec::new(),
            layers: Vec::new(),
            compression: 0,
            data: planes.to_vec(),
        }
    }

    pub fn bytes(&self) -> Vec<u8> {
        let mut out = b"8BPS".to_vec();
        out.extend_from_slice(&(if self.large { 2u16 } else { 1 }).to_be_bytes());
        out.extend_from_slice(&[0; 6]);
        out.extend_from_slice(&self.channels.to_be_bytes());
        out.extend_from_slice(&self.height.to_be_bytes());
        out.extend_from_slice(&self.width.to_be_bytes());
        out.extend_from_slice(&self.depth.to_be_bytes());
        out.extend_from_slice(&self.mode.to_be_bytes());
        out.extend_from_slice(&(self.colour_data.len() as u32).to_be_bytes());
        out.extend_from_slice(&self.colour_data);
        out.extend_from_slice(&(self.resources.len() as u32).to_be_bytes());
        out.extend_from_slice(&self.resources);
        out.extend_from_slice(&length(self.large, self.layers.len() as u64));
        out.extend_from_slice(&self.layers);
        out.extend_from_slice(&self.compression.to_be_bytes());
        out.extend_from_slice(&self.data);
        out
    }

    pub fn write(&self, dir: &tempfile::TempDir, name: &str) -> PathBuf {
        write(dir, name, &self.bytes())
    }
}

pub fn write(dir: &tempfile::TempDir, name: &str, bytes: &[u8]) -> PathBuf {
    let path = dir.path().join(name);
    std::fs::File::create(&path)
        .unwrap()
        .write_all(bytes)
        .unwrap();
    path
}

pub fn length(large: bool, value: u64) -> Vec<u8> {
    if large {
        value.to_be_bytes().to_vec()
    } else {
        (value as u32).to_be_bytes().to_vec()
    }
}

pub fn resource(id: u16, data: &[u8]) -> Vec<u8> {
    let mut out = b"8BIM".to_vec();
    out.extend_from_slice(&id.to_be_bytes());
    out.extend_from_slice(&[0, 0]);
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(data);
    if data.len() % 2 == 1 {
        out.push(0);
    }
    out
}

pub fn version_info(merged: bool) -> Vec<u8> {
    resource(1057, &[0, 0, 0, 1, u8::from(merged), 0, 0, 0, 0])
}

pub fn layer_count(large: bool, count: i16) -> Vec<u8> {
    let mut out = length(large, 2);
    out.extend_from_slice(&count.to_be_bytes());
    out.extend_from_slice(&0u32.to_be_bytes());
    out
}

pub fn tagged_layer_count(large: bool, key: &[u8; 4], count: i16) -> Vec<u8> {
    let mut out = length(large, 0);
    out.extend_from_slice(&0u32.to_be_bytes());
    out.extend_from_slice(b"8BIM");
    out.extend_from_slice(key);
    out.extend_from_slice(&length(large, 2));
    out.extend_from_slice(&count.to_be_bytes());
    out
}

pub fn packbits_literal(row: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    for chunk in row.chunks(128) {
        out.push((chunk.len() - 1) as u8);
        out.extend_from_slice(chunk);
    }
    out
}

pub fn rle(large: bool, rows: &[Vec<u8>]) -> Vec<u8> {
    let mut out = Vec::new();
    for row in rows {
        out.extend_from_slice(&if large {
            (row.len() as u32).to_be_bytes().to_vec()
        } else {
            (row.len() as u16).to_be_bytes().to_vec()
        });
    }
    for row in rows {
        out.extend_from_slice(row);
    }
    out
}

pub fn zlib(bytes: &[u8]) -> Vec<u8> {
    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(bytes).unwrap();
    encoder.finish().unwrap()
}

pub fn icc(space: &[u8; 4]) -> Vec<u8> {
    let mut profile = vec![0u8; 132];
    profile[..4].copy_from_slice(&132u32.to_be_bytes());
    profile[16..20].copy_from_slice(space);
    profile[36..40].copy_from_slice(b"acsp");
    profile
}
