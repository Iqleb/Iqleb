mod boxes;
mod codec;
mod read;
mod tags;
mod write;

pub use read::{open_m4a, M4aDecoder};
pub use write::M4aEncoder;
