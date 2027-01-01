const SYNC: u8 = 0x47;
const PACKETS: usize = 5;
const LONGEST_PACKET: usize = 204;

pub const TRANSPORT_STREAM_PROBE_BYTES: usize = (PACKETS - 1) * LONGEST_PACKET + 1;

pub fn transport_stream_layout(head: &[u8]) -> Option<(usize, usize)> {
    [(0, 188), (4, 192), (0, LONGEST_PACKET)]
        .into_iter()
        .find(|&(prefix, stride)| {
            (0..PACKETS).all(|packet| head.get(prefix + packet * stride) == Some(&SYNC))
        })
}

#[cfg(test)]
mod tests;
