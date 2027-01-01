use super::timestamp::Timebase;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Packet {
    pub stream: usize,
    pub pts: Option<i64>,
    pub dts: Option<i64>,
    pub duration: u64,
    pub keyframe: bool,
    pub data: Vec<u8>,
}

impl Packet {
    pub fn decode_time(&self) -> Option<i64> {
        self.dts.or(self.pts)
    }

    pub fn presentation_end_micros(&self, timebase: Timebase) -> Option<i64> {
        let start = self.pts.or(self.dts)?;
        let ticks = i64::try_from(self.duration).unwrap_or(i64::MAX);
        Some(timebase.to_micros(start.saturating_add(ticks)))
    }
}
