use super::with_temp_file;
use crate::format::OutputFormat;
use crate::{convert_with_resources, ConvertOptions, IqlebError, ResourceArbiter};

const MEMORY_BUDGET_BYTES: usize = 256 * 1024 * 1024;

const ROUTES: [(OutputFormat, Option<u32>); 4] = [
    (OutputFormat::Zip, Some(1)),
    (OutputFormat::Tar, None),
    (OutputFormat::TarGz, Some(1)),
    (OutputFormat::SevenZ, Some(1)),
];

fn routes(bytes: &[u8], ext: &str) -> Result<u64, IqlebError> {
    with_temp_file(bytes, ext, |input| {
        let _ = crate::inspect(input, None);
        let resources = ResourceArbiter::new(1, MEMORY_BUDGET_BYTES);
        let mut converted = 0;
        let mut refusal = None;
        for (to, archive_level) in ROUTES {
            let dir = tempfile::Builder::new()
                .prefix("iqleb-fuzz-out-")
                .tempdir()
                .expect("create temp directory for fuzz output");
            let output = dir.path().join(format!("output.{}", to.extension()));
            let options = ConvertOptions {
                to,
                archive_level,
                ..ConvertOptions::default()
            };
            match convert_with_resources(input, &output, &options, &resources, |_| {}) {
                Ok(_) => converted += 1,
                Err(error) => refusal = Some(error),
            }
        }
        match refusal {
            Some(error) if converted == 0 => Err(error),
            _ => Ok(converted),
        }
    })
}

pub fn archive_zip(bytes: &[u8]) -> Result<u64, IqlebError> {
    routes(bytes, "zip")
}

pub fn archive_tar(bytes: &[u8]) -> Result<u64, IqlebError> {
    routes(bytes, "tar")
}

pub fn archive_targz(bytes: &[u8]) -> Result<u64, IqlebError> {
    routes(bytes, "tgz")
}

pub fn archive_gzip(bytes: &[u8]) -> Result<u64, IqlebError> {
    routes(bytes, "gz")
}

pub fn archive_zstd(bytes: &[u8]) -> Result<u64, IqlebError> {
    routes(bytes, "zst")
}

pub fn archive_xz(bytes: &[u8]) -> Result<u64, IqlebError> {
    routes(bytes, "xz")
}

pub fn archive_bzip2(bytes: &[u8]) -> Result<u64, IqlebError> {
    routes(bytes, "bz2")
}

pub fn archive_lz4(bytes: &[u8]) -> Result<u64, IqlebError> {
    routes(bytes, "lz4")
}

pub fn archive_tarzst(bytes: &[u8]) -> Result<u64, IqlebError> {
    routes(bytes, "tar.zst")
}

pub fn archive_tarxz(bytes: &[u8]) -> Result<u64, IqlebError> {
    routes(bytes, "tar.xz")
}

pub fn archive_tarbz2(bytes: &[u8]) -> Result<u64, IqlebError> {
    routes(bytes, "tar.bz2")
}
