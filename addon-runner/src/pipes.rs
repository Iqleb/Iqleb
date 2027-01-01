use std::io::{BufRead, BufReader, Read, Write};
use std::sync::mpsc::{Receiver, SyncSender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crate::MAX_LINE;

const KEPT_ERRORS: usize = 65_536;
const KEPT_START: usize = 8192;

pub(crate) enum Output {
    Line(Vec<u8>),
    TooLong,
    Unfinished,
    Closed,
}

pub(crate) fn read_lines(output: Box<dyn Read + Send>, lines: SyncSender<Output>) {
    let mut output = BufReader::new(output);
    loop {
        let mut line = Vec::new();
        let read = (&mut output)
            .take(MAX_LINE as u64)
            .read_until(b'\n', &mut line);
        let ended = line.pop_if(|last| *last == b'\n').is_some();
        let found = match read {
            Ok(_) if ended => Output::Line(line),
            Ok(MAX_LINE) => Output::TooLong,
            Ok(0) | Err(_) => Output::Closed,
            Ok(_) => Output::Unfinished,
        };
        if lines.send(found).is_err() || !ended {
            return;
        }
    }
}

#[derive(Clone, Default)]
pub(crate) struct Tail(Arc<Mutex<Kept>>);

#[derive(Default)]
struct Kept {
    first: Vec<u8>,
    bytes: Vec<u8>,
    total: u64,
}

impl Tail {
    fn kept(&self) -> MutexGuard<'_, Kept> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn read(&self, mut stream: Box<dyn Read + Send>) {
        let mut buffer = [0; 8192];
        while let Ok(count @ 1..) = stream.read(&mut buffer) {
            let mut kept = self.kept();
            kept.total += count as u64;
            let room = KEPT_START - kept.first.len();
            kept.first.extend_from_slice(&buffer[..count.min(room)]);
            kept.bytes.extend_from_slice(&buffer[..count]);
            let surplus = kept.bytes.len().saturating_sub(KEPT_ERRORS);
            kept.bytes.drain(..surplus);
        }
    }

    pub(crate) fn total(&self) -> u64 {
        self.kept().total
    }

    pub(crate) fn first(&self) -> String {
        String::from_utf8_lossy(&self.kept().first).into_owned()
    }

    pub(crate) fn last(&self, count: usize) -> String {
        let kept = self.kept();
        let start = kept.bytes.len().saturating_sub(count);
        String::from_utf8_lossy(&kept.bytes[start..])
            .chars()
            .map(|letter| match letter {
                '\t' | '\n' => letter,
                _ if letter.is_control() => ' ',
                _ => letter,
            })
            .collect()
    }

    pub(crate) fn text(&self) -> String {
        let text = String::from_utf8_lossy(&self.kept().bytes)
            .lines()
            .map(iqleb_addons::clean)
            .collect::<Vec<_>>()
            .join("\n");
        let surplus = text.len().saturating_sub(KEPT_ERRORS);
        let start = (surplus..).find(|at| text.is_char_boundary(*at));
        text[start.unwrap_or(0)..].to_string()
    }
}

pub(crate) fn write_lines(mut input: Box<dyn Write + Send>, messages: Receiver<String>) {
    for message in messages {
        let sent = input
            .write_all(message.as_bytes())
            .and_then(|()| input.write_all(b"\n"))
            .and_then(|()| input.flush());
        if sent.is_err() {
            return;
        }
    }
}
