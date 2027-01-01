pub const PACKET: usize = 188;

pub struct Ts {
    pub prefix: usize,
    pub units: Vec<Vec<u8>>,
}

pub fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFF_u32;
    for &byte in data {
        crc ^= u32::from(byte) << 24;
        for _ in 0..8 {
            crc = if crc & 0x8000_0000 != 0 {
                (crc << 1) ^ 0x04C1_1DB7
            } else {
                crc << 1
            };
        }
    }
    crc
}

fn length_at(section: &[u8], at: usize) -> usize {
    usize::from(u16::from_be_bytes([section[at], section[at + 1]]) & 0x0FFF)
}

fn described_streams(section: &[u8]) -> Vec<(u8, u16, Vec<u8>)> {
    let mut at = 12 + length_at(section, 10);
    let end = 3 + length_at(section, 1) - 4;
    let mut streams = Vec::new();
    while at + 5 <= end {
        let next = at + 5 + length_at(section, at + 3);
        streams.push((
            section[at],
            u16::from_be_bytes([section[at + 1], section[at + 2]]) & 0x1FFF,
            section[at + 5..next].to_vec(),
        ));
        at = next;
    }
    streams
}

impl Ts {
    pub fn parse(bytes: &[u8]) -> Ts {
        let prefix = if bytes[0] == 0x47 { 0 } else { 4 };
        let stride = prefix + PACKET;
        Ts {
            prefix,
            units: bytes.chunks(stride).map(<[u8]>::to_vec).collect(),
        }
    }

    pub fn bytes(&self) -> Vec<u8> {
        self.units.concat()
    }

    pub fn packet(&self, index: usize) -> &[u8] {
        &self.units[index][self.prefix..]
    }

    pub fn packet_mut(&mut self, index: usize) -> &mut [u8] {
        let prefix = self.prefix;
        &mut self.units[index][prefix..]
    }

    pub fn pid(&self, index: usize) -> u16 {
        let packet = self.packet(index);
        (u16::from(packet[1] & 0x1F) << 8) | u16::from(packet[2])
    }

    pub fn payload_offset(&self, index: usize) -> Option<usize> {
        let packet = self.packet(index);
        let adaptation = (packet[3] >> 4) & 3;
        if adaptation & 1 == 0 {
            return None;
        }
        Some(if adaptation & 2 != 0 {
            5 + usize::from(packet[4])
        } else {
            4
        })
    }

    pub fn starts_unit(&self, index: usize) -> bool {
        self.packet(index)[1] & 0x40 != 0
    }

    pub fn indices_of(&self, pid: u16) -> Vec<usize> {
        (0..self.units.len())
            .filter(|index| self.pid(*index) == pid)
            .collect()
    }

    fn section(&self, pid: u16) -> (usize, &[u8]) {
        let index = self.indices_of(pid)[0];
        let offset = self.payload_offset(index).unwrap() + 1;
        (offset, &self.packet(index)[offset..])
    }

    pub fn streams(&self) -> Vec<(u8, u16)> {
        described_streams(self.section(self.pmt_pid()).1)
            .into_iter()
            .map(|(kind, pid, _)| (kind, pid))
            .collect()
    }

    pub fn pmt_pid(&self) -> u16 {
        let (_, section) = self.section(0);
        u16::from_be_bytes([section[10], section[11]]) & 0x1FFF
    }

    pub fn program_number(&self) -> u16 {
        let (_, section) = self.section(0);
        u16::from_be_bytes([section[8], section[9]])
    }

    pub fn video_pid(&self) -> u16 {
        self.streams()
            .into_iter()
            .find(|(kind, _)| matches!(kind, 0x02 | 0x1B | 0x24))
            .expect("a video stream")
            .1
    }

    pub fn audio_pid(&self) -> u16 {
        self.streams()
            .into_iter()
            .find(|(kind, _)| matches!(kind, 0x03 | 0x04 | 0x0F | 0x11 | 0x81 | 0x87))
            .expect("an audio stream")
            .1
    }

    pub fn unit_for(&self, packet: Vec<u8>) -> Vec<u8> {
        let mut unit = vec![0_u8; self.prefix];
        unit.extend(packet);
        unit
    }

    pub fn edit_streams(&mut self, edit: impl FnOnce(&mut Vec<(u8, u16, Vec<u8>)>)) {
        let pmt_pid = self.pmt_pid();
        let (offset, section) = self.section(pmt_pid);
        let mut streams = described_streams(section);
        let mut rebuilt = section[..12 + length_at(section, 10)].to_vec();
        edit(&mut streams);
        for (kind, pid, descriptors) in &streams {
            rebuilt.push(*kind);
            rebuilt.extend_from_slice(&(0xE000 | pid).to_be_bytes());
            rebuilt.extend_from_slice(&(0xF000 | descriptors.len() as u16).to_be_bytes());
            rebuilt.extend_from_slice(descriptors);
        }
        let total = rebuilt.len() - 3 + 4;
        rebuilt[1] = 0xB0 | ((total >> 8) as u8 & 0x0F);
        rebuilt[2] = total as u8;
        let crc = crc32(&rebuilt);
        rebuilt.extend_from_slice(&crc.to_be_bytes());
        for index in self.indices_of(pmt_pid) {
            let packet = self.packet_mut(index);
            packet[offset..offset + rebuilt.len()].copy_from_slice(&rebuilt);
            packet[offset + rebuilt.len()..].fill(0xFF);
        }
    }

    pub fn add_streams(&mut self, extra: &[(u8, u16, Vec<u8>)]) {
        self.edit_streams(|streams| streams.extend_from_slice(extra));
    }

    pub fn set_stream_type(&mut self, pid: u16, kind: u8) {
        self.edit_streams(|streams| {
            for stream in streams.iter_mut().filter(|stream| stream.1 == pid) {
                stream.0 = kind;
            }
        });
    }

    pub fn section_packet(&self, pid: u16, counter: u8, section: &[u8]) -> Vec<u8> {
        let mut body = section.to_vec();
        let crc = crc32(&body);
        body.extend_from_slice(&crc.to_be_bytes());
        let mut packet = vec![
            0x47,
            0x40 | (pid >> 8) as u8 & 0x1F,
            pid as u8,
            0x10 | counter,
            0,
        ];
        packet.extend_from_slice(&body);
        packet.resize(PACKET, 0xFF);
        self.unit_for(packet)
    }

    pub fn pmt_unit(
        &self,
        pmt_pid: u16,
        program: u16,
        counter: u8,
        streams: &[(u8, u16)],
    ) -> Vec<u8> {
        let length = 9 + streams.len() * 5 + 4;
        let mut section = vec![0x02, 0xB0 | (length >> 8) as u8 & 0x0F, length as u8];
        section.extend_from_slice(&program.to_be_bytes());
        section.extend_from_slice(&[0xC1, 0, 0, 0xE1, 0x00, 0xF0, 0x00]);
        for (kind, pid) in streams {
            section.push(*kind);
            section.extend_from_slice(&(0xE000 | pid).to_be_bytes());
            section.extend_from_slice(&[0xF0, 0x00]);
        }
        self.section_packet(pmt_pid, counter, &section)
    }

    pub fn set_programs(&mut self, programs: &[(u16, u16)]) {
        let length = 5 + programs.len() * 4 + 4;
        assert!(length + 4 < PACKET - 1, "the PAT fits one packet");
        let mut section = vec![0x00, 0xB0 | (length >> 8) as u8 & 0x0F, length as u8, 0, 1];
        section.extend_from_slice(&[0xC1, 0, 0]);
        for (number, pid) in programs {
            section.extend_from_slice(&number.to_be_bytes());
            section.extend_from_slice(&(0xE000 | pid).to_be_bytes());
        }
        for index in self.indices_of(0) {
            let counter = self.packet(index)[3] & 0xF;
            self.units[index] = self.section_packet(0, counter, &section);
        }
    }

    pub fn timestamps(&self, pid: u16) -> Vec<u64> {
        self.indices_of(pid)
            .into_iter()
            .filter(|index| self.starts_unit(*index))
            .filter_map(|index| {
                let offset = self.payload_offset(index)?;
                let packet = self.packet(index);
                (packet[offset..offset + 3] == [0, 0, 1] && packet[offset + 7] >> 6 >= 2)
                    .then(|| read_timestamp(&packet[offset + 9..offset + 14]))
            })
            .collect()
    }

    pub fn push_pes(&mut self, pid: u16, stream_id: u8, pts: Option<u64>, payload: &[u8]) {
        let mut pes = vec![0, 0, 1, stream_id, 0, 0];
        match pts {
            Some(pts) => {
                pes.extend_from_slice(&[0x80, 0x80, 5]);
                pes.extend_from_slice(&timestamp(0x20, pts));
            }
            None => pes.extend_from_slice(&[0x80, 0x00, 0]),
        }
        pes.extend_from_slice(payload);
        let length = pes.len() - 6;
        if length <= 0xFFFF {
            pes[4..6].copy_from_slice(&(length as u16).to_be_bytes());
        }
        let mut counter = 0_u8;
        for (position, chunk) in pes.chunks(PACKET - 4).enumerate() {
            let mut packet = vec![0x47, (pid >> 8) as u8 & 0x1F, pid as u8, 0x10 | counter];
            if position == 0 {
                packet[1] |= 0x40;
            }
            counter = (counter + 1) & 0xF;
            if chunk.len() < PACKET - 4 {
                let stuffing = PACKET - 4 - chunk.len();
                packet[3] |= 0x20;
                if stuffing == 1 {
                    packet.push(0);
                } else {
                    packet.push((stuffing - 1) as u8);
                    packet.push(0);
                    packet.extend(std::iter::repeat_n(0xFF, stuffing - 2));
                }
            }
            packet.extend_from_slice(chunk);
            let unit = self.unit_for(packet);
            self.units.push(unit);
        }
    }

    pub fn patch_timestamps(&mut self, index: usize, delta: i64) {
        let offset = self.payload_offset(index).unwrap();
        let packet = self.packet_mut(index);
        if packet[offset..offset + 3] != [0, 0, 1] {
            return;
        }
        let flags = packet[offset + 7] >> 6;
        let fields = match flags {
            2 => 1,
            3 => 2,
            _ => 0,
        };
        for field in 0..fields {
            let at = offset + 9 + field * 5;
            let marker = packet[at] & 0xF0;
            let value = read_timestamp(&packet[at..at + 5]);
            let value = (value as i64 + delta).rem_euclid(1 << 33) as u64;
            packet[at..at + 5].copy_from_slice(&timestamp(marker, value));
        }
    }
}

pub fn timestamp(marker: u8, value: u64) -> [u8; 5] {
    [
        marker | (((value >> 30) & 7) as u8) << 1 | 1,
        (value >> 22) as u8,
        (((value >> 15) & 0x7F) as u8) << 1 | 1,
        (value >> 7) as u8,
        ((value & 0x7F) as u8) << 1 | 1,
    ]
}

pub fn read_timestamp(field: &[u8]) -> u64 {
    (u64::from((field[0] >> 1) & 7) << 30)
        | (u64::from(field[1]) << 22)
        | (u64::from(field[2] >> 1) << 15)
        | (u64::from(field[3]) << 7)
        | u64::from(field[4] >> 1)
}
