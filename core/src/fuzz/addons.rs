use std::io::Write;

use iqleb_addon_runner::{Message, Session, Task};
use iqleb_addons::Manifest;

use crate::format::{AddonValidator, InputFormat};

const ID: &str = "example-photo";
const VALIDATORS: [AddonValidator; 10] = [
    AddonValidator::AacInMp4,
    AddonValidator::Reader(InputFormat::Png),
    AddonValidator::Reader(InputFormat::Jpeg),
    AddonValidator::Reader(InputFormat::Webp),
    AddonValidator::Reader(InputFormat::Bmp),
    AddonValidator::Reader(InputFormat::Tiff),
    AddonValidator::Reader(InputFormat::Wav),
    AddonValidator::Reader(InputFormat::Aiff),
    AddonValidator::Reader(InputFormat::Flac),
    AddonValidator::Reader(InputFormat::Mp3),
];

pub fn addon_protocol(bytes: &[u8]) -> Result<(), String> {
    let (task, program) = match bytes.first() {
        Some(b'i') => (Task::Inspect, None),
        Some(b'p') => (Task::Convert, Some("/proc/self/fd/3")),
        _ => (Task::Convert, None),
    };
    let lines = bytes.get(1..).unwrap_or_default();
    let mut session = Session::new(ID, "1.0.0", task, program);
    for line in lines.split(|byte| *byte == b'\n') {
        let message = session.read(line).map_err(|refused| refused.0)?;
        if let Message::Run(_) = message {
            session.program_ended();
        }
        if session.is_finished() {
            return Ok(());
        }
    }
    Err("it is not finished".to_string())
}

pub fn addon_manifest(bytes: &[u8]) -> Result<(), String> {
    let manifest = Manifest::read(bytes, ID).map_err(|error| error.to_string())?;
    let _ = manifest.executable_here();
    assert!(manifest.used_routes().count() + manifest.unused_routes().count() > 0);
    Ok(())
}

pub fn addon_output(bytes: &[u8]) -> Result<(), String> {
    let (kind, bytes) = bytes.split_first().ok_or("it is empty")?;
    let validator = VALIDATORS[usize::from(*kind) % VALIDATORS.len()];
    let mut file = tempfile::NamedTempFile::new().map_err(|error| error.to_string())?;
    file.write_all(bytes).map_err(|error| error.to_string())?;
    crate::addon::check(file.path(), validator, &|| false)
}
