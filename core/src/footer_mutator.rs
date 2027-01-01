const MAGIC: [u8; 4] = *b"PAR1";

const TRAILER_SIZE: usize = 8;

pub fn is_footer_shaped(buf: &[u8], size: usize) -> bool {
    let size = size.min(buf.len());
    if size < TRAILER_SIZE + 4 {
        return false;
    }
    if buf[..4] != MAGIC {
        return false;
    }
    if buf[size - 4..size] != MAGIC {
        return false;
    }
    let metadata_len = u32::from_le_bytes(buf[size - 8..size - 4].try_into().unwrap()) as usize;
    metadata_len + TRAILER_SIZE <= size
}

pub fn mutate_metadata_region(seed: u32, buf: &mut [u8], size: usize) -> usize {
    let size = size.min(buf.len());
    if !is_footer_shaped(buf, size) {
        return size;
    }
    let region_start = 4usize;
    let region_end = size - TRAILER_SIZE;
    let region_len = region_end - region_start;
    if region_len == 0 {
        return size;
    }

    let mut rng = SplitMix64::new(u64::from(seed) | (u64::from(seed) << 32));
    let flips = 1 + (rng.next() % 8) as usize;
    for _ in 0..flips {
        let at = region_start + (rng.next() % region_len as u64) as usize;
        buf[at] ^= (rng.next() & 0xFF) as u8;
    }
    size
}

struct SplitMix64(u64);

impl SplitMix64 {
    fn new(seed: u64) -> Self {
        SplitMix64(seed)
    }

    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
}

#[cfg(test)]
mod tests;
