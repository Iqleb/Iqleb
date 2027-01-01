mod support;
#[path = "../common/outside_tool.rs"]
mod tool;

mod docx;
mod epub;
mod fixtures;
mod lists;
mod page_parts;
mod pictures;
mod rtl;
mod structure;
mod tables;
#[cfg(unix)]
mod time_limit;
mod xlsx;
