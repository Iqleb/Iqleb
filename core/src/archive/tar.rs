mod header;
mod read;
mod write;

pub(crate) use header::looks_like_tar;
pub use read::TarReader;
pub use write::TarWriter;

pub(super) fn format_name(filter: Option<super::codec::Codec>) -> &'static str {
    use super::codec::Codec;
    match filter {
        None => "TAR",
        Some(Codec::Gzip) => "TAR.GZ",
        Some(Codec::Zstd) => "TAR.ZST",
        Some(Codec::Xz) => "TAR.XZ",
        Some(Codec::Bzip2) => "TAR.BZ2",
        Some(Codec::Lz4) => unreachable!("lz4 does not wrap tar"),
    }
}
