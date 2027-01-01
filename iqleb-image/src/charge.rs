use std::fmt;
use std::io::{self, Read};
use std::sync::OnceLock;

use crate::guard::MAX_DECODE_ALLOC_BYTES;

const MIB: u64 = 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChargeShortfall {
    pub required: u64,
    pub limit: u64,
}

static CHARGE_SOURCE: OnceLock<fn(u64) -> Result<(), ChargeShortfall>> = OnceLock::new();

pub fn set_charge_source(source: fn(u64) -> Result<(), ChargeShortfall>) {
    let _ = CHARGE_SOURCE.set(source);
}

#[derive(Debug)]
pub(crate) struct ChargeRefusal {
    pub(crate) stage: &'static str,
    pub(crate) shortfall: ChargeShortfall,
}

impl fmt::Display for ChargeRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} requires {} MiB; limit is {} MiB",
            self.stage,
            self.shortfall.required.div_ceil(MIB),
            self.shortfall.limit / MIB
        )
    }
}

impl std::error::Error for ChargeRefusal {}

pub(crate) fn charge(stage: &'static str, bytes: u64) -> Result<(), ChargeRefusal> {
    let outcome = match CHARGE_SOURCE.get() {
        Some(source) => source(bytes),
        None if bytes <= MAX_DECODE_ALLOC_BYTES => Ok(()),
        None => Err(ChargeShortfall {
            required: bytes,
            limit: MAX_DECODE_ALLOC_BYTES,
        }),
    };
    outcome.map_err(|shortfall| ChargeRefusal { stage, shortfall })
}

pub(crate) fn charge_io(stage: &'static str, bytes: u64) -> io::Result<()> {
    charge(stage, bytes).map_err(io::Error::other)
}

pub(crate) fn refusal_in(error: &io::Error) -> Option<&ChargeRefusal> {
    error.get_ref()?.downcast_ref::<ChargeRefusal>()
}

pub(crate) fn keep_refusal<T>(outcome: io::Result<Option<T>>) -> io::Result<Option<T>> {
    match outcome {
        Err(error) if refusal_in(&error).is_some() => Err(error),
        other => Ok(other.ok().flatten()),
    }
}

pub(crate) fn charged_vec(stage: &'static str, count: u64) -> io::Result<Vec<u8>> {
    charge_io(stage, count)?;
    let mut value = Vec::new();
    usize::try_from(count)
        .ok()
        .and_then(|count| value.try_reserve_exact(count).ok())
        .ok_or_else(|| {
            let limit = charge(stage, u64::MAX)
                .err()
                .map_or(count.saturating_sub(1), |refusal| refusal.shortfall.limit);
            io::Error::other(ChargeRefusal {
                stage,
                shortfall: ChargeShortfall {
                    required: count,
                    limit,
                },
            })
        })?;
    Ok(value)
}

pub(crate) fn charged_read_exact(
    reader: &mut impl Read,
    stage: &'static str,
    count: u64,
) -> io::Result<Vec<u8>> {
    let mut buffer = charged_vec(stage, count)?;
    let read = reader.take(count).read_to_end(&mut buffer)?;
    if read as u64 == count {
        Ok(buffer)
    } else {
        Err(io::ErrorKind::UnexpectedEof.into())
    }
}

pub(crate) fn charged_read_to_end(
    reader: &mut impl Read,
    stage: &'static str,
    count: u64,
) -> io::Result<Vec<u8>> {
    let mut buffer = charged_vec(stage, count)?;
    reader.take(count).read_to_end(&mut buffer)?;
    Ok(buffer)
}
