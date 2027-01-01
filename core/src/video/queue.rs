use std::collections::VecDeque;

use super::packet::Packet;
use super::timestamp::Timebase;

#[derive(Debug)]
pub struct PacketQueue {
    timebases: Vec<Timebase>,
    lanes: Vec<VecDeque<Packet>>,
    max_packets: usize,
    max_bytes: usize,
    packets: usize,
    bytes: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QueueFull;

impl PacketQueue {
    pub fn new(timebases: Vec<Timebase>, max_packets: usize, max_bytes: usize) -> Self {
        Self {
            lanes: timebases.iter().map(|_| VecDeque::new()).collect(),
            timebases,
            max_packets: max_packets.max(1),
            max_bytes: max_bytes.max(1),
            packets: 0,
            bytes: 0,
        }
    }

    pub fn len(&self) -> usize {
        self.packets
    }

    pub fn is_empty(&self) -> bool {
        self.packets == 0
    }

    pub fn bytes(&self) -> usize {
        self.bytes
    }

    pub fn is_full(&self) -> bool {
        self.packets >= self.max_packets || self.bytes >= self.max_bytes
    }

    pub fn has_every_stream(&self) -> bool {
        self.lanes.iter().all(|lane| !lane.is_empty())
    }

    pub fn push(&mut self, packet: Packet) -> Result<(), QueueFull> {
        if self.is_full() {
            return Err(QueueFull);
        }
        self.packets += 1;
        self.bytes += packet.data.len();
        self.lanes[packet.stream].push_back(packet);
        Ok(())
    }

    pub fn pop(&mut self) -> Option<Packet> {
        let mut best: Option<(usize, i64)> = None;
        for (stream, lane) in self.lanes.iter().enumerate() {
            let Some(time) = lane.front().and_then(Packet::decode_time) else {
                continue;
            };
            let earlier = best.is_none_or(|(held, held_time)| {
                self.timebases[stream]
                    .compare(time, self.timebases[held], held_time)
                    .is_lt()
            });
            if earlier {
                best = Some((stream, time));
            }
        }
        let (stream, _) = best?;
        let packet = self.lanes[stream].pop_front()?;
        self.packets -= 1;
        self.bytes -= packet.data.len();
        Some(packet)
    }
}
