use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, Value};

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum FromCore {
    Hello {
        protocol: Vec<u32>,
        core: String,
        features: Vec<String>,
    },
    Convert(Convert),
    Inspect {
        job: u64,
        input: Input,
        limits: Limits,
    },
    Ran(Ran),
    Cancel,
}

impl FromCore {
    pub fn read(line: &[u8]) -> serde_json::Result<Self> {
        serde_json::from_slice::<Map<String, Value>>(line)?;
        serde_json::from_slice(line)
    }
}

fn present<'de, D: Deserializer<'de>>(value: D) -> Result<Option<String>, D::Error> {
    String::deserialize(value).map(Some)
}

fn percent<'de, D: Deserializer<'de>>(value: D) -> Result<Option<u8>, D::Error> {
    match u8::deserialize(value)? {
        quality @ 1..=100 => Ok(Some(quality)),
        _ => Err(serde::de::Error::custom("quality is not from 1 to 100")),
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Convert {
    pub job: u64,
    pub input: Input,
    pub output: Output,
    pub options: Options,
    pub limits: Limits,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Input {
    pub handle: u64,
    pub format: String,
    pub size: u64,
    #[serde(default, deserialize_with = "present")]
    pub path: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Output {
    pub directory: String,
    pub name: String,
    pub format: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct Options {
    #[serde(default, deserialize_with = "percent")]
    pub quality: Option<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Limits {
    pub wall_seconds: u64,
    pub stall_seconds: u64,
    pub memory_bytes: u64,
    pub output_bytes: u64,
    pub runs: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Ran {
    pub run: u32,
    #[serde(deserialize_with = "Option::deserialize")]
    pub exit: Option<i32>,
    pub output: String,
    pub errors: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum ToCore {
    Hello {
        protocol: u32,
        id: String,
        version: String,
    },
    Progress {
        fraction: f64,
    },
    Note {
        code: NoteCode,
        #[serde(skip_serializing_if = "Option::is_none")]
        text: Option<String>,
    },
    Run {
        args: Vec<String>,
    },
    Done,
    Inspected(Inspected),
    Error {
        code: ErrorCode,
        #[serde(skip_serializing_if = "Option::is_none")]
        text: Option<String>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum NoteCode {
    AnimationDropped,
    BitDepthReduced,
    ChannelsMixed,
    ColorProfileDropped,
    LossyEncode,
    MetadataDropped,
    Resampled,
    StreamDropped,
    TagsDropped,
    TransparencyFlattened,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ErrorCode {
    InvalidData,
    UnsupportedContent,
    NeedsMemory,
    LimitExceeded,
    ProgramMissingFeature,
    Internal,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Inspected {
    pub container: String,
    pub streams: Vec<Stream>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Stream {
    pub kind: Kind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub codec: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub channels: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sample_rate: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    Image,
    Audio,
    Video,
    Other,
}
