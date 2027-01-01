use std::fmt::Write as _;

use crate::support::{word, Rng};

pub(crate) const SCHEMA: [(&str, &str); 12] = [
    ("id", "int64"),
    ("account_id", "int64"),
    ("amount", "float64"),
    ("tax_rate", "float64"),
    ("quantity", "int64"),
    ("active", "bool"),
    ("created_date", "date32"),
    ("event_ts", "timestamp_us"),
    ("region", "utf8"),
    ("category", "utf8"),
    ("status", "utf8"),
    ("note", "utf8"),
];

const REGIONS: [&str; 8] = [
    "north", "south", "east", "west", "central", "coastal", "highland", "island",
];
const STATUSES: [&str; 5] = ["pending", "paid", "shipped", "refunded", "cancelled"];
const FIRST_DAY: u64 = 16_436;
const DAY_SPAN: u64 = 4_018;
const DAY_MICROS: u64 = 86_400_000_000;

pub(crate) struct Row {
    pub(crate) id: i64,
    pub(crate) account_id: i64,
    pub(crate) amount_cents: i64,
    pub(crate) tax_bp: i64,
    pub(crate) quantity: i64,
    pub(crate) active: bool,
    pub(crate) days: i32,
    pub(crate) micros: i64,
    pub(crate) region: &'static str,
    pub(crate) category: &'static str,
    pub(crate) status: &'static str,
    pub(crate) note: Option<String>,
}

pub(crate) fn day(rng: &mut Rng) -> u64 {
    FIRST_DAY + rng.below(DAY_SPAN)
}

pub(crate) struct Rows {
    rng: Rng,
    id: i64,
}

impl Rows {
    pub(crate) fn new(seed: u64) -> Self {
        Self {
            rng: Rng::new(seed),
            id: 0,
        }
    }
}

impl Iterator for Rows {
    type Item = Row;

    fn next(&mut self) -> Option<Row> {
        let rng = &mut self.rng;
        self.id += 1;
        let days = day(rng);
        let note = match rng.below(20) {
            0 | 1 => None,
            2..=6 => Some(format!(
                "{}, {} {}",
                word(rng),
                word(rng),
                rng.below(10_000)
            )),
            _ => Some(format!("{} {} {}", word(rng), word(rng), rng.below(10_000))),
        };
        Some(Row {
            id: self.id,
            account_id: 100_000 + rng.below(900_000) as i64,
            amount_cents: rng.below(10_000_000) as i64,
            tax_bp: rng.below(2_501) as i64,
            quantity: 1 + rng.below(500) as i64,
            active: rng.below(5) != 0,
            days: days as i32,
            micros: (days * DAY_MICROS + rng.below(DAY_MICROS)) as i64,
            region: REGIONS[rng.below(REGIONS.len() as u64) as usize],
            category: word(rng),
            status: STATUSES[rng.below(STATUSES.len() as u64) as usize],
            note,
        })
    }
}

fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + i64::from(month <= 2), month, day)
}

pub(crate) fn iso_date(days: i64) -> String {
    let (year, month, day) = civil(days);
    format!("{year:04}-{month:02}-{day:02}")
}

impl Row {
    fn date(&self) -> String {
        iso_date(i64::from(self.days))
    }

    fn timestamp(&self) -> String {
        let micros = self.micros.rem_euclid(DAY_MICROS as i64);
        let seconds = micros / 1_000_000;
        format!(
            "{}T{:02}:{:02}:{:02}.{:06}",
            self.date(),
            seconds / 3_600,
            seconds / 60 % 60,
            seconds % 60,
            micros % 1_000_000
        )
    }

    pub(crate) fn amount(&self) -> f64 {
        self.amount_cents as f64 / 100.0
    }

    pub(crate) fn tax_rate(&self) -> f64 {
        self.tax_bp as f64 / 10_000.0
    }

    fn decimals(&self) -> (String, String) {
        (
            format!("{}.{:02}", self.amount_cents / 100, self.amount_cents % 100),
            format!("0.{:04}", self.tax_bp),
        )
    }

    pub(crate) fn write_csv(&self, out: &mut String) {
        let (amount, tax) = self.decimals();
        let note = match &self.note {
            Some(note) if note.contains(',') => format!("\"{note}\""),
            Some(note) => note.clone(),
            None => String::new(),
        };
        writeln!(
            out,
            "{},{},{amount},{tax},{},{},{},{},{},{},{},{note}",
            self.id,
            self.account_id,
            self.quantity,
            self.active,
            self.date(),
            self.timestamp(),
            self.region,
            self.category,
            self.status,
        )
        .expect("write to a String");
    }

    pub(crate) fn write_json(&self, out: &mut String) {
        let (amount, tax) = self.decimals();
        let note = self
            .note
            .as_ref()
            .map_or_else(|| "null".to_owned(), |note| format!("\"{note}\""));
        write!(
            out,
            "{{\"id\":{},\"account_id\":{},\"amount\":{amount},\"tax_rate\":{tax},\"quantity\":{},\"active\":{},\"created_date\":\"{}\",\"event_ts\":\"{}\",\"region\":\"{}\",\"category\":\"{}\",\"status\":\"{}\",\"note\":{note}}}",
            self.id,
            self.account_id,
            self.quantity,
            self.active,
            self.date(),
            self.timestamp(),
            self.region,
            self.category,
            self.status,
        )
        .expect("write to a String");
    }
}

pub(crate) fn csv_header() -> String {
    let names: Vec<&str> = SCHEMA.iter().map(|(name, _)| *name).collect();
    format!("{}\n", names.join(","))
}
