use serde::Serialize;
use std::fmt;

use crate::IqlebError;

pub const MIN_ZSTD_LEVEL: i32 = 1;
pub const MAX_ZSTD_LEVEL: i32 = 22;
pub const DEFAULT_ZSTD_LEVEL: i32 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Codec {
    #[default]
    Snappy,
    Zstd {
        level: i32,
    },
    Gzip,
    Lz4,
    None,
}

impl fmt::Display for Codec {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Codec::Snappy => f.write_str("snappy"),
            Codec::Zstd { level } => write!(f, "zstd:{level}"),
            Codec::Gzip => f.write_str("gzip"),
            Codec::Lz4 => f.write_str("lz4"),
            Codec::None => f.write_str("none"),
        }
    }
}

impl std::str::FromStr for Codec {
    type Err = IqlebError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "snappy" => Ok(Codec::Snappy),
            "zstd" => Ok(Codec::Zstd {
                level: DEFAULT_ZSTD_LEVEL,
            }),
            "gzip" => Ok(Codec::Gzip),
            "lz4" => Ok(Codec::Lz4),
            "none" => Ok(Codec::None),
            other => match other.strip_prefix("zstd:") {
                Some(raw) => {
                    let level = raw
                        .parse::<i32>()
                        .ok()
                        .filter(|l| (MIN_ZSTD_LEVEL..=MAX_ZSTD_LEVEL).contains(l));
                    match level {
                        Some(level) => Ok(Codec::Zstd { level }),
                        None => Err(IqlebError::InvalidZstdLevel {
                            given: raw.to_string(),
                        }),
                    }
                }
                None => Err(IqlebError::UnknownCodec {
                    given: other.to_string(),
                }),
            },
        }
    }
}
