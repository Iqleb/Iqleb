use std::collections::hash_map::RandomState;
use std::hash::BuildHasher;

const SHARDS: usize = 64;
const MIN_SLOTS: usize = 16;

#[derive(Default)]
struct Shard {
    slots: Vec<u64>,
    len: usize,
}

impl Shard {
    fn insert(&mut self, digest: u64) -> bool {
        if (self.len + 1) * 20 > self.slots.len() * 17 {
            self.grow();
        }
        let added = Self::place(&mut self.slots, digest);
        self.len += usize::from(added);
        added
    }

    fn grow(&mut self) {
        let mut slots = vec![0; (self.slots.len() / 4 * 5).max(MIN_SLOTS)];
        for &digest in self.slots.iter().filter(|&&digest| digest != 0) {
            Self::place(&mut slots, digest);
        }
        self.slots = slots;
    }

    fn place(slots: &mut [u64], digest: u64) -> bool {
        let mut at = ((u128::from(digest >> 6) * slots.len() as u128) >> 58) as usize;
        loop {
            match slots[at] {
                0 => {
                    slots[at] = digest;
                    return true;
                }
                held if held == digest => return false,
                _ => at = (at + 1) % slots.len(),
            }
        }
    }
}

pub(super) struct KeyDigests {
    hasher: RandomState,
    shards: Vec<Shard>,
    members: u64,
}

impl KeyDigests {
    pub(super) fn new() -> Self {
        Self {
            hasher: RandomState::new(),
            shards: (0..SHARDS).map(|_| Shard::default()).collect(),
            members: 0,
        }
    }

    pub(super) fn members(&self) -> u64 {
        self.members
    }

    pub(super) fn record(&mut self, key: &str) -> bool {
        self.members += 1;
        self.insert(key)
    }

    #[cfg(test)]
    pub(super) fn seed(&mut self, key: &str) {
        self.insert(key);
    }

    fn insert(&mut self, key: &str) -> bool {
        let digest = self.hasher.hash_one(key).max(1);
        self.shards[digest as usize % SHARDS].insert(digest)
    }
}
