use super::parts::{
    read_shared_strings, read_shared_strings_bounded, read_styles, read_styles_bounded,
    MAX_STYLES_XML_BYTES,
};
use super::*;
use crate::format::SheetKind;
use std::fs::File;
use std::io::{Read, Write};
use std::path::PathBuf;

mod amplification_limits;
mod batch_limits;
mod byte_order_marks;
mod downstream_tag;
mod inflated_cache;
mod limit_tags;
mod refused_worker;
mod shared_strings_limits;
mod sheet_reading;
mod styles_limits;
mod support;
mod worker_lifecycle;
mod xlsx_preflight_scaling;
