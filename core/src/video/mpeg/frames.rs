pub(super) enum Probe<T> {
    Frame { length: usize, info: T },
    Incomplete,
    Invalid,
}

pub(super) struct RawFrame<T> {
    pub offset: u64,
    pub data: Vec<u8>,
    pub info: T,
}

pub(super) struct FrameSplitter<T> {
    probe: fn(&[u8]) -> Probe<T>,
    buffer: Vec<u8>,
    base: u64,
}

pub(super) struct Split<T> {
    pub frames: Vec<RawFrame<T>>,
    pub skipped: usize,
}

impl<T> FrameSplitter<T> {
    pub(super) fn new(probe: fn(&[u8]) -> Probe<T>) -> Self {
        Self {
            probe,
            buffer: Vec::new(),
            base: 0,
        }
    }

    pub(super) fn buffered(&self) -> usize {
        self.buffer.len()
    }

    pub(super) fn end_offset(&self) -> u64 {
        self.base + self.buffer.len() as u64
    }

    pub(super) fn push(&mut self, data: &[u8], flush: bool) -> Split<T> {
        self.buffer.extend_from_slice(data);
        let mut frames = Vec::new();
        let mut skipped = 0;
        let mut index = 0;
        while index < self.buffer.len() {
            let rest = &self.buffer[index..];
            match (self.probe)(rest) {
                Probe::Invalid => {
                    skipped += 1;
                    index += 1;
                }
                Probe::Incomplete => {
                    if flush {
                        index = self.buffer.len();
                    }
                    break;
                }
                Probe::Frame { length, info } => {
                    if length > rest.len() {
                        if flush {
                            index = self.buffer.len();
                        }
                        break;
                    }
                    let confirmed = if length == rest.len() {
                        flush
                    } else {
                        match (self.probe)(&rest[length..]) {
                            Probe::Frame { .. } => true,
                            Probe::Incomplete => flush,
                            Probe::Invalid => {
                                skipped += 1;
                                index += 1;
                                continue;
                            }
                        }
                    };
                    if !confirmed {
                        break;
                    }
                    frames.push(RawFrame {
                        offset: self.base + index as u64,
                        data: rest[..length].to_vec(),
                        info,
                    });
                    index += length;
                }
            }
        }
        self.buffer.drain(..index);
        self.base += index as u64;
        Split { frames, skipped }
    }
}
