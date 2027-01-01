#![cfg_attr(all(windows, target_env = "msvc"), allow(linker_messages))]

pub mod identity;
pub mod menu;

#[cfg(windows)]
pub mod command;
#[cfg(windows)]
mod stream_check;
