use super::*;

mod infer;
mod tags;

pub(super) use self::infer::{infer_outline, BULLETS, SYMBOL_BULLETS};
pub(super) use self::tags::{read_tags, Tag, Tags};

pub(super) struct Line {
    pub(super) element: usize,
    pub(super) height_emu: i64,
    pub(super) x_emu: i64,
    pub(super) y_emu: i64,
    pub(super) mcid: Option<u32>,
    pub(super) tag: Option<Tag>,
}
