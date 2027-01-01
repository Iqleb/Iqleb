use crate::archive::entry::Timestamp;

const TICKS_PER_SECOND: u64 = 10_000_000;
const EPOCH_GAP_SECONDS: i64 = 11_644_473_600;

pub(in crate::archive) fn from_filetime(ticks: u64) -> Timestamp {
    Timestamp {
        seconds: (ticks / TICKS_PER_SECOND) as i64 - EPOCH_GAP_SECONDS,
        nanos: (ticks % TICKS_PER_SECOND) as u32 * 100,
    }
}

pub(super) fn to_filetime(time: Timestamp) -> u64 {
    (time.seconds + EPOCH_GAP_SECONDS) as u64 * TICKS_PER_SECOND + u64::from(time.nanos / 100)
}

pub(super) fn filetime_range() -> (i64, i64) {
    (
        -EPOCH_GAP_SECONDS,
        (u64::MAX / TICKS_PER_SECOND) as i64 - EPOCH_GAP_SECONDS,
    )
}
