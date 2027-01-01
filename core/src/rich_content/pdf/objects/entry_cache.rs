use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};

const MIN_CACHED_DICTIONARY_BYTES: usize = 256;
const MAX_CACHED_KEY_BYTES: usize = 64;
const MAX_CACHED_ENTRIES: usize = 4096;

#[derive(Default)]
pub(in crate::rich_content::pdf) struct PairHasher(u64);

impl Hasher for PairHasher {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for byte in bytes {
            self.write_u64(u64::from(*byte));
        }
    }

    fn write_u64(&mut self, value: u64) {
        self.0 = (self.0.rotate_left(5) ^ value).wrapping_mul(0x517c_c1b7_2722_0a95);
    }

    fn write_usize(&mut self, value: usize) {
        self.write_u64(value as u64);
    }
}

pub(in crate::rich_content::pdf) type PairState = BuildHasherDefault<PairHasher>;

type DictionaryKey = (usize, usize);
type Lookups = HashMap<Vec<u8>, Option<(usize, usize)>, PairState>;

#[derive(Default)]
struct EntryCache {
    ranges: Vec<(usize, usize)>,
    #[cfg(test)]
    probes: u64,
    entries: HashMap<DictionaryKey, Lookups, PairState>,
    remembered: usize,
}

thread_local! {
    static CACHE: RefCell<EntryCache> = RefCell::new(EntryCache::default());
}

pub(in crate::rich_content::pdf) struct EntryCacheScope;

impl EntryCacheScope {
    pub(in crate::rich_content::pdf) fn new<'a>(
        buffers: impl IntoIterator<Item = &'a [u8]>,
    ) -> Self {
        CACHE.with(|cache| {
            let mut cache = cache.borrow_mut();
            cache.entries.clear();
            cache.remembered = 0;
            #[cfg(test)]
            {
                cache.probes = 0;
            }
            cache.ranges = buffers
                .into_iter()
                .map(|buffer| (buffer.as_ptr() as usize, buffer.len()))
                .collect();
            cache.ranges.sort_unstable();
        });
        Self
    }
}

impl Drop for EntryCacheScope {
    fn drop(&mut self) {
        CACHE.with(|cache| {
            let mut cache = cache.borrow_mut();
            cache.entries.clear();
            cache.remembered = 0;
            cache.ranges.clear();
        });
    }
}

fn cacheable(cache: &mut EntryCache, bytes: &[u8]) -> bool {
    if bytes.len() < MIN_CACHED_DICTIONARY_BYTES {
        return false;
    }
    let start = bytes.as_ptr() as usize;
    let (mut low, mut high) = (0, cache.ranges.len());
    while low < high {
        #[cfg(test)]
        {
            cache.probes += 1;
        }
        let middle = low + (high - low) / 2;
        if cache.ranges[middle].0 <= start {
            low = middle + 1;
        } else {
            high = middle;
        }
    }
    low.checked_sub(1)
        .map(|index| cache.ranges[index])
        .is_some_and(|(base, length)| start + bytes.len() <= base + length)
}

#[cfg(test)]
pub(in crate::rich_content::pdf) fn range_probes() -> u64 {
    CACHE.with(|cache| cache.borrow().probes)
}

#[cfg(test)]
pub(in crate::rich_content::pdf) fn remembered_entries() -> usize {
    CACHE.with(|cache| cache.borrow().entries.values().map(HashMap::len).sum())
}

pub(super) fn cached_entry<'a>(bytes: &'a [u8], key: &[u8]) -> Option<Option<&'a [u8]>> {
    CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        if !cacheable(&mut cache, bytes) {
            return None;
        }
        let start = bytes.as_ptr() as usize;
        cache
            .entries
            .get(&(start, bytes.len()))?
            .get(key)
            .map(|found| found.map(|(from, to)| &bytes[from..to]))
    })
}

pub(super) fn remember_entry(bytes: &[u8], key: &[u8], found: Option<&[u8]>) {
    CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        if key.len() > MAX_CACHED_KEY_BYTES || !cacheable(&mut cache, bytes) {
            return;
        }
        let start = bytes.as_ptr() as usize;
        if cache.remembered >= MAX_CACHED_ENTRIES {
            cache.entries.clear();
            cache.remembered = 0;
        }
        let span = found.map(|slice| {
            let from = slice.as_ptr() as usize - start;
            (from, from + slice.len())
        });
        let added = cache
            .entries
            .entry((start, bytes.len()))
            .or_default()
            .insert(key.to_vec(), span)
            .is_none();
        cache.remembered += usize::from(added);
    });
}
