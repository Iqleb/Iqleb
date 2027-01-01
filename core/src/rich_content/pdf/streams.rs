use super::*;

mod contents;
mod decode;
mod filters;
mod flate;
mod predictor;

pub(super) use self::contents::decode_page_contents;
pub(super) use self::decode::decode_stream;
use self::filters::stream_filters;
pub(super) use self::filters::{decode_stage, StreamFilter};
pub(super) use self::flate::StreamOrigin;
use self::flate::{decode_flate, StreamSink};
use self::predictor::Predictor;

const DECODE_CHUNK_BYTES: usize = 32 * 1024;
const MAX_PREDICTOR_ROW_BYTES: u64 = 1024 * 1024;
const MAX_CACHED_CONTENT_BYTES: usize = 4 * 1024 * 1024;
