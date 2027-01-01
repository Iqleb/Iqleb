use crate::document_security::{SafetyCode, SafetyError, WorkControl};

use super::{MAX_NESTING, MAX_VALUES};

const CHECKPOINT_BYTES: usize = 64 * 1024;

pub(super) fn check(bytes: &[u8], control: &WorkControl) -> Result<(), SafetyError> {
    let mut depth = 0usize;
    let mut values = 0u64;
    let mut in_string = false;
    let mut escaped = false;
    for chunk in bytes.chunks(CHECKPOINT_BYTES) {
        control.checkpoint()?;
        for &byte in chunk {
            if in_string {
                match byte {
                    _ if escaped => escaped = false,
                    b'\\' => escaped = true,
                    b'"' => in_string = false,
                    _ => {}
                }
                continue;
            }
            match byte {
                b'"' => in_string = true,
                b'[' | b'{' => {
                    depth += 1;
                    values += 1;
                    if depth > MAX_NESTING {
                        return Err(SafetyError::limit(
                            "notebook-json",
                            "JSON nesting depth",
                            depth as u64,
                            MAX_NESTING as u64,
                        ));
                    }
                }
                b']' | b'}' => depth = depth.saturating_sub(1),
                b',' => values += 1,
                _ => {}
            }
            if values > MAX_VALUES {
                return Err(SafetyError::limit(
                    "notebook-json",
                    "JSON values",
                    values,
                    MAX_VALUES,
                ));
            }
        }
    }
    if bytes.is_empty() {
        return Err(SafetyError::new(
            SafetyCode::Malformed,
            "notebook-json",
            "the file is empty",
        ));
    }
    Ok(())
}
