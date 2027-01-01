use std::io;

use flate2::{Compress, Compression, FlushCompress, Status};

use super::write::Central;
use crate::archive::crew::Halt;

const SCRATCH_BYTES: usize = 64 * 1024;
pub(super) const WINDOW_BYTES: usize = 32 * 1024;
pub(super) const PIECE_BYTES: usize = 8 * WINDOW_BYTES;

pub(super) enum Part {
    Header(Vec<u8>),
    Body(Vec<u8>),
    Piece {
        bytes: Vec<u8>,
        dictionary: Vec<u8>,
        last: bool,
    },
    End(Box<Central>),
}

impl Part {
    pub(super) fn bytes(&self) -> usize {
        match self {
            Self::Header(bytes) | Self::Body(bytes) | Self::Piece { bytes, .. } => bytes.len(),
            Self::End(_) => 0,
        }
    }
}

pub(super) fn pack(level: u32, parts: Vec<Part>, halt: &Halt) -> io::Result<Vec<Part>> {
    parts
        .into_iter()
        .map(|part| {
            let Part::Piece {
                bytes,
                dictionary,
                last,
            } = part
            else {
                return Ok(part);
            };
            let mut packed = Vec::new();
            let mut deflater = Deflater::new(level, &dictionary)?;
            for window in bytes.chunks(WINDOW_BYTES) {
                halt.check()?;
                deflater.feed(window, &mut packed)?;
            }
            deflater.end_piece(last, &mut packed)?;
            Ok(Part::Body(packed))
        })
        .collect()
}

pub(super) struct Deflater {
    engine: Compress,
    scratch: Vec<u8>,
}

impl Deflater {
    pub(super) fn new(level: u32, dictionary: &[u8]) -> io::Result<Self> {
        let mut engine = Compress::new(Compression::new(level), false);
        if !dictionary.is_empty() {
            engine.set_dictionary(dictionary)?;
        }
        Ok(Self {
            engine,
            scratch: vec![0; SCRATCH_BYTES],
        })
    }

    fn run(&mut self, mut input: &[u8], flush: FlushCompress, out: &mut Vec<u8>) -> io::Result<()> {
        loop {
            let (read, written) = (self.engine.total_in(), self.engine.total_out());
            let status = self.engine.compress(input, &mut self.scratch, flush)?;
            input = &input[(self.engine.total_in() - read) as usize..];
            let filled = (self.engine.total_out() - written) as usize;
            out.extend_from_slice(&self.scratch[..filled]);
            if status == Status::StreamEnd || input.is_empty() && filled < SCRATCH_BYTES {
                return Ok(());
            }
        }
    }

    pub(super) fn feed(&mut self, window: &[u8], out: &mut Vec<u8>) -> io::Result<()> {
        self.run(window, FlushCompress::None, out)
    }

    pub(super) fn end_piece(&mut self, last: bool, out: &mut Vec<u8>) -> io::Result<()> {
        let flush = if last {
            FlushCompress::Finish
        } else {
            FlushCompress::Sync
        };
        self.run(&[], flush, out)
    }
}
