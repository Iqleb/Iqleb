use std::ops::Range;
use std::path::PathBuf;

pub fn fixture(name: &str) -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/ogg-vorbis")
        .join(name);
    std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

pub fn pages(bytes: &[u8]) -> Vec<Range<usize>> {
    let mut at = 0;
    let mut pages = Vec::new();
    while at < bytes.len() {
        assert_eq!(&bytes[at..at + 4], b"OggS");
        let segments = usize::from(bytes[at + 26]);
        let body: usize = bytes[at + 27..at + 27 + segments]
            .iter()
            .map(|lace| usize::from(*lace))
            .sum();
        let end = at + 27 + segments + body;
        pages.push(at..end);
        at = end;
    }
    pages
}

fn crc(bytes: &[u8]) -> u32 {
    bytes.iter().fold(0_u32, |mut crc, byte| {
        crc ^= u32::from(*byte) << 24;
        for _ in 0..8 {
            crc = if crc & 0x8000_0000 != 0 {
                (crc << 1) ^ 0x04C1_1DB7
            } else {
                crc << 1
            };
        }
        crc
    })
}

pub fn reseal(bytes: &mut [u8], page: Range<usize>) {
    bytes[page.start + 22..page.start + 26].fill(0);
    let sum = crc(&bytes[page.clone()]);
    bytes[page.start + 22..page.start + 26].copy_from_slice(&sum.to_le_bytes());
}

pub fn edit_page(mut bytes: Vec<u8>, index: usize, edit: impl FnOnce(&mut [u8])) -> Vec<u8> {
    let page = pages(&bytes)[index].clone();
    edit(&mut bytes[page.clone()]);
    reseal(&mut bytes, page);
    bytes
}

pub fn page(
    serial: u32,
    sequence: u32,
    flags: u8,
    granule: u64,
    lacing: &[u8],
    body: &[u8],
) -> Vec<u8> {
    let mut page = b"OggS\0".to_vec();
    page.push(flags);
    page.extend(granule.to_le_bytes());
    page.extend(serial.to_le_bytes());
    page.extend(sequence.to_le_bytes());
    page.extend([0; 4]);
    page.push(lacing.len() as u8);
    page.extend(lacing);
    page.extend(body);
    let end = page.len();
    reseal(&mut page, 0..end);
    page
}

pub fn lacing(packet: usize) -> Vec<u8> {
    let mut lacing = vec![255; packet / 255];
    lacing.push((packet % 255) as u8);
    lacing
}

pub fn packet_page(
    serial: u32,
    sequence: u32,
    flags: u8,
    granule: u64,
    packets: &[&[u8]],
) -> Vec<u8> {
    let lacing: Vec<u8> = packets
        .iter()
        .flat_map(|packet| lacing(packet.len()))
        .collect();
    page(serial, sequence, flags, granule, &lacing, &packets.concat())
}

pub fn serial(bytes: &[u8]) -> u32 {
    u32::from_le_bytes(bytes[14..18].try_into().unwrap())
}

pub fn ident(channels: u8, rate: u32) -> Vec<u8> {
    let mut packet = b"\x01vorbis".to_vec();
    packet.extend(0_u32.to_le_bytes());
    packet.push(channels);
    packet.extend(rate.to_le_bytes());
    packet.extend([0; 12]);
    packet.push(0xB8);
    packet.push(1);
    packet
}

pub fn comment(entries: &[&str]) -> Vec<u8> {
    let mut packet = b"\x03vorbis".to_vec();
    packet.extend(4_u32.to_le_bytes());
    packet.extend(b"test");
    packet.extend((entries.len() as u32).to_le_bytes());
    for entry in entries {
        packet.extend((entry.len() as u32).to_le_bytes());
        packet.extend(entry.as_bytes());
    }
    packet.push(1);
    packet
}

#[derive(Default)]
pub struct BitWriter {
    bytes: Vec<u8>,
    bits: usize,
}

impl BitWriter {
    pub fn put(&mut self, value: u64, count: u32) -> &mut Self {
        for bit in 0..count {
            if self.bits.is_multiple_of(8) {
                self.bytes.push(0);
            }
            let last = self.bytes.len() - 1;
            self.bytes[last] |=
                ((value.checked_shr(bit).unwrap_or(0) & 1) as u8) << (self.bits % 8);
            self.bits += 1;
        }
        self
    }

    pub fn finish(&self) -> Vec<u8> {
        self.bytes.clone()
    }
}

pub fn setup_with_codebooks(count: u64, entries: u64, dimensions: u64) -> Vec<u8> {
    let mut bits = BitWriter::default();
    bits.put(count - 1, 8);
    for _ in 0..count {
        bits.put(0x56_4342, 24)
            .put(dimensions, 16)
            .put(entries, 24)
            .put(1, 1)
            .put(0, 5);
        bits.put(entries, 64 - entries.leading_zeros());
        let values = (1..=entries)
            .take_while(|root| {
                root.checked_pow(dimensions as u32)
                    .is_some_and(|power| power <= entries)
            })
            .count() as u32;
        bits.put(1, 4).put(0, 64).put(0, 4).put(0, 1).put(0, values);
    }
    [b"\x05vorbis".as_slice(), &bits.finish()].concat()
}

pub fn stream_of(headers: &[Vec<u8>], audio: &[&[u8]], granule: u64) -> Vec<u8> {
    let serial = 0x1234_5678;
    let mut file = packet_page(serial, 0, 2, 0, &[&headers[0]]);
    file.extend(packet_page(serial, 1, 0, 0, &[&headers[1], &headers[2]]));
    file.extend(packet_page(serial, 2, 4, granule, audio));
    file
}
