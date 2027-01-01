use std::io::{Read, Result, Write};
use std::path::{Path, PathBuf};

use crate::Limits;

pub struct Launch<'a> {
    pub executable: &'a Path,
    pub arguments: &'a [String],
    pub files: &'a [PathBuf],
    pub staging: &'a Path,
    pub input: &'a Path,
    pub input_by_path: bool,
    pub limits: &'a Limits,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Exit {
    pub status: Option<i32>,
    pub exceeded: Option<Exceeded>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Exceeded {
    ProcessorTime,
    FileSize,
}

pub trait Process {
    fn poll(&mut self) -> Result<Option<Exit>>;
    fn kill(&mut self);
    fn hold_memory(&mut self) -> Result<u64>;
    fn release_memory(&mut self) -> Result<()>;
}

pub struct Started {
    pub input: Box<dyn Write + Send>,
    pub output: Box<dyn Read + Send>,
    pub errors: Box<dyn Read + Send>,
    pub process: Box<dyn Process>,
    pub input_handle: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotStarted {
    Sandbox(String),
    Program(String),
}

pub trait Sandbox {
    fn unavailable(&self) -> Option<String> {
        None
    }

    fn start(&self, launch: &Launch) -> std::result::Result<Started, NotStarted>;
}

pub fn why_not(system: &str) -> &'static str {
    match system {
        "macos" => {
            "add-ons are not available on macOS yet, because macOS has no supported way for Iqleb to lock in a program it starts"
        }
        "windows" => "add-ons are not available on Windows yet",
        _ => "add-ons need Linux on a 64-bit x86 processor",
    }
}

pub struct Refusing;

impl Sandbox for Refusing {
    fn unavailable(&self) -> Option<String> {
        Some(why_not(std::env::consts::OS).to_string())
    }

    fn start(&self, _: &Launch) -> std::result::Result<Started, NotStarted> {
        Err(NotStarted::Sandbox(
            why_not(std::env::consts::OS).to_string(),
        ))
    }
}
