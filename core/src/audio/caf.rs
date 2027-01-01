mod alac;
mod read;
mod write;

pub(super) use alac::CafAlacDecoder;
pub use read::open_caf;
pub use write::CafEncoder;
