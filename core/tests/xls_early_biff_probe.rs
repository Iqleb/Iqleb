use std::collections::BTreeMap;
use std::path::Path;

use crate::common::parallel;
use crate::xls_sst_surrogate::record;
use crate::xls_stream_names::compound;

use iqleb_core::{convert, ConvertOptions, OutputFormat};

pub(crate) const BOF_IDS: [u16; 4] = [0x0809, 0x0009, 0x0209, 0x0409];
pub(crate) const VERSIONS: [u16; 7] = [0x0002, 0x0200, 0x0003, 0x0300, 0x0004, 0x0400, 0x0007];
const FORMULA_IDS: [u16; 3] = [0x0006, 0x0206, 0x0406];
const NAME_IDS: [u16; 2] = [0x0018, 0x0218];
const FIRST_TOKENS: [u8; 14] = [
    0x3A, 0x5A, 0x7A, 0x3B, 0x5B, 0x7B, 0x3C, 0x3D, 0x1E, 0x17, 0x19, 0x44, 0x25, 0x00,
];

struct Seeded(u64);

impl Seeded {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, bound: usize) -> usize {
        (self.next() % bound as u64) as usize
    }

    fn pick<T: Copy>(&mut self, items: &[T]) -> T {
        items[self.below(items.len())]
    }

    fn bytes(&mut self, count: usize) -> Vec<u8> {
        (0..count).map(|_| self.next() as u8).collect()
    }
}

pub(crate) fn bof(id: u16, version: u16, substream: u16) -> Vec<u8> {
    let mut data = version.to_le_bytes().to_vec();
    data.extend(substream.to_le_bytes());
    data.extend([0; 4]);
    record(id, &data)
}

fn tokens(seed: &mut Seeded, count: usize) -> Vec<u8> {
    let mut out = seed.bytes(count);
    if let Some(first) = out.first_mut() {
        *first = seed.pick(&FIRST_TOKENS);
    }
    out
}

fn formula(seed: &mut Seeded, id: u16, row: u16) -> Vec<u8> {
    let mut data = row.to_le_bytes().to_vec();
    data.extend([0, 0, 0, 0]);
    let result: [u8; 8] = match seed.below(3) {
        0 => 2.5f64.to_le_bytes(),
        1 => [0, 0, 0, 0, 0, 0, 0xFF, 0xFF],
        _ => [1, 0, 1, 0, 0, 0, 0xFF, 0xFF],
    };
    data.extend(result);
    data.extend([0; 6]);
    let rgce = seed.below(24);
    let declared = match seed.below(3) {
        0 => rgce,
        1 => rgce + 1 + seed.below(4_000),
        _ => 0,
    };
    data.extend((declared as u16).to_le_bytes());
    data.extend(tokens(seed, rgce));
    if seed.below(2) == 0 {
        data.truncate(seed.below(data.len() + 1));
    }
    record(id, &data)
}

fn name(seed: &mut Seeded, id: u16) -> Vec<u8> {
    let characters = seed.below(12);
    let rgce = seed.below(26);
    let declared = match seed.below(3) {
        0 => rgce,
        1 => rgce + 1 + seed.below(4_000),
        _ => seed.below(8),
    };
    let mut data = vec![0, 0, 0, characters as u8];
    data.extend((declared as u16).to_le_bytes());
    data.extend([0; 8]);
    data.extend(vec![b'n'; characters]);
    data.extend(tokens(seed, rgce));
    if seed.below(2) == 0 {
        data.truncate(seed.below(data.len() + 1));
    }
    record(id, &data)
}

pub(crate) fn pre_biff8(id: u16, version: u16) -> bool {
    id == 0x0809 && matches!(version, 0x0002 | 0x0200 | 0x0007 | 0x0300 | 0x0400)
}

pub(crate) fn boundsheet(family: Family, offset: usize) -> Vec<u8> {
    let mut data = (offset as u32).to_le_bytes().to_vec();
    data.extend([0, 0, 1]);
    if !pre_biff8(family.bof, family.version) {
        data.push(0);
    }
    data.push(b'S');
    record(0x0085, &data)
}

pub(crate) fn label(family: Family, row: u16, text: &str) -> Vec<u8> {
    let mut data = row.to_le_bytes().to_vec();
    data.extend([0, 0, 0, 0]);
    data.extend((text.len() as u16).to_le_bytes());
    if !pre_biff8(family.bof, family.version) {
        data.push(0);
    }
    data.extend(text.as_bytes());
    record(0x0204, &data)
}

#[derive(Clone, Copy)]
pub(crate) struct Family {
    pub bof: u16,
    pub version: u16,
    pub formula: Option<u16>,
    pub name: Option<u16>,
}

pub(crate) fn families() -> Vec<Family> {
    let mut found = Vec::new();
    for bof in BOF_IDS {
        for version in VERSIONS {
            for id in FORMULA_IDS {
                found.push(Family {
                    bof,
                    version,
                    formula: Some(id),
                    name: None,
                });
            }
            for id in NAME_IDS {
                found.push(Family {
                    bof,
                    version,
                    formula: None,
                    name: Some(id),
                });
            }
        }
    }
    found
}

pub(crate) fn probe_book(seed: u64, family: Family) -> Vec<u8> {
    let mut seed = Seeded(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let (id, version) = (family.bof, family.version);
    let mut globals = Vec::new();
    if let Some(name_id) = family.name {
        for _ in 0..1 + seed.below(2) {
            globals.extend(name(&mut seed, name_id));
        }
    }
    let head = bof(id, version, 5).len() + globals.len() + boundsheet(family, 0).len() + 4;
    let mut stream = bof(id, version, 5);
    stream.extend(globals);
    stream.extend(boundsheet(family, head));
    stream.extend(record(0x000A, &[]));
    stream.extend(bof(id, version, 0x10));
    stream.extend(label(family, 0, "v"));
    if let Some(formula_id) = family.formula {
        for row in 1..=1 + seed.below(3) as u16 {
            stream.extend(formula(&mut seed, formula_id, row));
        }
    }
    stream.extend(label(family, 9, "w"));
    stream.extend(record(0x000A, &[]));
    stream
}

pub(crate) fn outcome(seed: u64, family: Family) -> String {
    outcome_in(tempfile::tempdir().unwrap().path(), seed, family)
}

pub(crate) fn outcome_in(dir: &Path, seed: u64, family: Family) -> String {
    let book = dir.join("book.xls");
    std::fs::write(
        &book,
        compound(&[("Workbook", &probe_book(seed, family))], 512),
    )
    .unwrap();
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        ..Default::default()
    };
    match convert(&book, &dir.join("book.csv"), &options, |_| {}) {
        Ok(_) => "converted".to_string(),
        Err(error) => error.to_string().replace(dir.to_str().unwrap(), "<dir>"),
    }
}

fn tally(family: Family, seeds: impl Iterator<Item = u64>) -> BTreeMap<String, usize> {
    let mut found = BTreeMap::new();
    for seed in seeds {
        let message = outcome(seed, family);
        let key = if message.contains("probably damaged") {
            "damaged".to_string()
        } else if message == "converted" {
            message
        } else {
            message
                .split(" at offset")
                .next()
                .unwrap_or(&message)
                .chars()
                .filter(|c| !c.is_ascii_digit())
                .collect()
        };
        *found.entry(key).or_default() += 1;
    }
    found
}

const BOUNDED_SEEDS: u64 = 25;

#[test]
fn a_bounded_early_biff_probe_ends_in_no_panic() {
    let families = families();
    let probed = parallel::in_processes(
        "xls_early_biff_probe::a_bounded_early_biff_probe_ends_in_no_panic",
        0..families.len(),
        |picked| {
            picked
                .map(|at| {
                    let family = families[at];
                    let found = tally(family, 1..=BOUNDED_SEEDS);
                    assert!(
                        !found.contains_key("damaged"),
                        "{:#06x} {:#06x} {:?} {:?}: {found:?}",
                        family.bof,
                        family.version,
                        family.formula,
                        family.name
                    );
                })
                .count()
        },
    );
    assert!(probed.is_none_or(|probed| probed == families.len()));
}
