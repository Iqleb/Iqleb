use std::cell::RefCell;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::rc::Rc;

use super::page_work::Ramp;

#[cfg(test)]
use super::FILE_READS;

pub(super) const WINDOW: usize = 16 * 1024;

#[derive(Default)]
struct Slot {
    start: u64,
    bytes: Vec<u8>,
}

impl Slot {
    fn holds(&self, position: u64) -> bool {
        position >= self.start && position - self.start < self.bytes.len() as u64
    }
}

struct Window {
    file: File,
    length: Option<u64>,
    position: u64,
    slots: [Slot; 2],
    ramp: Ramp,
}

#[derive(Clone)]
pub(super) struct SharedFile(Rc<RefCell<Window>>);

impl SharedFile {
    pub(super) fn new(file: File) -> Self {
        Self(Rc::new(RefCell::new(Window {
            file,
            length: None,
            position: 0,
            slots: Default::default(),
            ramp: Ramp::default(),
        })))
    }
}

impl Read for SharedFile {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let mut guard = self.0.borrow_mut();
        let window = &mut *guard;
        let mut ramp = std::mem::take(&mut window.ramp);
        let read = ramp.read(buffer, |buffer| window.read(buffer));
        window.ramp = ramp;
        read
    }
}

impl Window {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let window = self;
        let position = window.position;
        let slot = match window.slots.iter().position(|slot| slot.holds(position)) {
            Some(slot) => slot,
            None if buffer.len() >= WINDOW => {
                window.file.seek(SeekFrom::Start(position))?;
                let read = window.file.read(buffer)?;
                window.position += read as u64;
                return Ok(read);
            }
            None => {
                #[cfg(test)]
                FILE_READS.set(FILE_READS.get() + 1);
                let slot = usize::from(position >= WINDOW as u64);
                let start = if slot == 0 { 0 } else { position };
                window.file.seek(SeekFrom::Start(start))?;
                let target = &mut window.slots[slot];
                target.bytes.resize(WINDOW, 0);
                let read = window.file.read(&mut target.bytes)?;
                target.bytes.truncate(read);
                target.start = start;
                if !target.holds(position) {
                    return Ok(0);
                }
                slot
            }
        };
        let slot = &window.slots[slot];
        let from = (position - slot.start) as usize;
        let read = buffer.len().min(slot.bytes.len() - from);
        buffer[..read].copy_from_slice(&slot.bytes[from..from + read]);
        window.position += read as u64;
        Ok(read)
    }
}

impl Seek for SharedFile {
    fn seek(&mut self, target: SeekFrom) -> io::Result<u64> {
        let mut guard = self.0.borrow_mut();
        let window = &mut *guard;
        let position = match target {
            SeekFrom::Start(position) => Some(position),
            SeekFrom::Current(delta) => window.position.checked_add_signed(delta),
            SeekFrom::End(delta) => {
                let length = match window.length {
                    Some(length) => length,
                    None => *window.length.insert(window.file.seek(SeekFrom::End(0))?),
                };
                length.checked_add_signed(delta)
            }
        };
        window.ramp = Ramp::default();
        window.position = position.ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?;
        Ok(window.position)
    }
}
