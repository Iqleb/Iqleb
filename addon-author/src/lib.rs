#![forbid(unsafe_code)]
#![doc = include_str!("../README.md")]

const _: Option<&str> = option_env!("IQLEB_CHECKOUT");

mod messages;
mod talk;

pub use messages::{
    Convert, ErrorCode, FromCore, Input, Inspected, Kind, Limits, NoteCode, Options, Output, Ran,
    Stream, ToCore,
};
pub use talk::{serve, Answer, Job, Refusal, Talk, Task};
