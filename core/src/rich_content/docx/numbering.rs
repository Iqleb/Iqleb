use super::*;

pub(super) const LIST_LEVELS: usize = 9;

pub(super) const MAX_ORDERED_NUMBER: u32 = 999_999_999;

pub(super) const MAX_LETTER_NUMBER: u32 = 780;

pub(super) const MAX_LIST_TEXT_BYTES: usize = 64;

#[derive(Clone, Debug, Default)]
pub(super) struct Numbering {
    pub(super) abstracts: BTreeMap<String, BTreeMap<u8, ListLevel>>,
    pub(super) instances: BTreeMap<String, NumberingInstance>,
    pub(super) counters: BTreeMap<String, [Option<u32>; LIST_LEVELS]>,
    pub(super) restarted: BTreeSet<(String, u8)>,
    pub(super) anchor: Option<String>,
    pub(super) touched: Option<CounterUndo>,
    pub(super) deferred: Option<CounterUndo>,
}

#[derive(Clone, Debug)]
pub(super) struct CounterUndo {
    key: String,
    row: Option<[Option<u32>; LIST_LEVELS]>,
    restarted: Option<(String, u8)>,
}

#[derive(Clone, Debug, Default)]
pub(super) struct NumberingInstance {
    pub(super) abstract_id: Option<String>,
    pub(super) levels: BTreeMap<u8, ListLevel>,
    pub(super) starts: BTreeMap<u8, u32>,
}

#[derive(Clone, Debug, Default)]
pub(super) struct ListLevel {
    pub(super) start: Option<u32>,
    pub(super) format: Option<String>,
    pub(super) text: Option<String>,
    pub(super) indent: Option<u32>,
    pub(super) restart: Option<u32>,
    pub(super) unsupported: bool,
}

impl Numbering {
    pub(super) fn defer_undo(&mut self) {
        self.deferred = self.touched.take();
    }

    pub(super) fn discard_deferred_undo(&mut self) {
        self.deferred = None;
    }

    pub(super) fn apply_deferred_undo(&mut self) {
        if let Some(undo) = self.deferred.take() {
            match undo.row {
                Some(row) => self.counters.insert(undo.key, row),
                None => self.counters.remove(&undo.key),
            };
            if let Some(entry) = undo.restarted {
                self.restarted.remove(&entry);
            }
        }
    }

    pub(super) fn item_level_at(&self, indent: u32) -> Option<u8> {
        let instance = self.instances.get(self.anchor.as_deref()?)?;
        let shared = self.abstracts.get(instance.abstract_id.as_deref()?)?;
        (0..LIST_LEVELS as u8).find(|level| {
            instance
                .levels
                .get(level)
                .or_else(|| shared.get(level))
                .is_some_and(|definition| definition.indent == Some(indent))
        })
    }

    pub(super) fn item(&mut self, num_id: &str, level: u8) -> Option<ListItem> {
        let instance = self.instances.get(num_id)?;
        let abstract_id = instance.abstract_id.as_deref()?;
        let shared = self.abstracts.get(abstract_id)?;
        let definition = |level: usize| {
            let level = u8::try_from(level).ok()?;
            instance.levels.get(&level).or_else(|| shared.get(&level))
        };
        let start = |level: usize, overridden: bool| {
            u8::try_from(level)
                .ok()
                .filter(|_| overridden)
                .and_then(|level| instance.starts.get(&level).copied())
                .or_else(|| definition(level).and_then(|definition| definition.start))
                .unwrap_or(0)
        };
        let index = usize::from(level);
        let current = definition(index).filter(|definition| !definition.unsupported)?;
        let format = current.format.as_deref()?;
        let text = current
            .text
            .as_deref()
            .filter(|text| text.len() <= MAX_LIST_TEXT_BYTES)?;
        let key = if instance.levels.is_empty() || !instance.starts.is_empty() {
            format!("abstract {abstract_id}")
        } else {
            format!("num {num_id}")
        };
        self.anchor = Some(num_id.to_owned());
        let restart = instance.starts.contains_key(&level)
            && self.restarted.insert((num_id.to_owned(), level));
        self.touched = Some(CounterUndo {
            row: self.counters.get(&key).copied(),
            restarted: restart.then(|| (num_id.to_owned(), level)),
            key: key.clone(),
        });
        let counters = self.counters.entry(key).or_insert([None; LIST_LEVELS]);
        if restart {
            counters[index] = None;
        }
        let number = match counters[index] {
            Some(previous) => previous.checked_add(1)?,
            None => start(index, restart),
        };
        counters[index] = Some(number);
        for (deeper, counter) in counters.iter_mut().enumerate().skip(index + 1) {
            if definition(deeper)
                .and_then(|definition| definition.restart)
                .is_none_or(|restart| u32::from(level) < restart)
            {
                *counter = None;
            }
        }
        if format == "bullet" {
            let marker = if text
                .chars()
                .any(|character| ('\u{E000}'..='\u{F8FF}').contains(&character))
            {
                "•".to_owned()
            } else {
                text.to_owned()
            };
            return (!marker.trim().is_empty()).then_some(ListItem {
                level,
                number: None,
                marker,
            });
        }
        if number > MAX_ORDERED_NUMBER {
            return None;
        }
        format_list_number(number, format)?;
        let mut marker = String::new();
        let mut characters = text.chars().peekable();
        while let Some(character) = characters.next() {
            let referenced = characters
                .peek()
                .and_then(|digit| digit.to_digit(10))
                .filter(|digit| (1..=LIST_LEVELS as u32).contains(digit));
            match (character, referenced) {
                ('%', Some(digit)) => {
                    characters.next();
                    let referenced = digit as usize - 1;
                    let value = counters[referenced].unwrap_or_else(|| {
                        let pending = !self
                            .restarted
                            .contains(&(num_id.to_owned(), referenced as u8));
                        start(referenced, pending)
                    });
                    let format = definition(referenced)?.format.as_deref()?;
                    marker.push_str(&format_list_number(value, format)?);
                }
                (character, _) => marker.push(character),
            }
        }
        (!marker.trim().is_empty()).then_some(ListItem {
            level,
            number: Some(number),
            marker,
        })
    }
}

pub(in crate::rich_content) fn format_list_number(value: u32, format: &str) -> Option<String> {
    match format {
        "decimal" => Some(value.to_string()),
        "decimalZero" => Some(format!("{value:02}")),
        "upperLetter" => list_letters(value),
        "lowerLetter" => list_letters(value).map(|letters| letters.to_ascii_lowercase()),
        "upperRoman" => roman_numeral(value),
        "lowerRoman" => roman_numeral(value).map(|numeral| numeral.to_ascii_lowercase()),
        _ => None,
    }
}

pub(super) fn list_letters(value: u32) -> Option<String> {
    let index = value
        .checked_sub(1)
        .filter(|_| value <= MAX_LETTER_NUMBER)?;
    let letter = char::from(b'A' + (index % 26) as u8);
    Some(letter.to_string().repeat(index as usize / 26 + 1))
}

pub(super) fn roman_numeral(mut value: u32) -> Option<String> {
    if !(1..=3999).contains(&value) {
        return None;
    }
    let mut numeral = String::new();
    for (unit, symbol) in [
        (1000, "M"),
        (900, "CM"),
        (500, "D"),
        (400, "CD"),
        (100, "C"),
        (90, "XC"),
        (50, "L"),
        (40, "XL"),
        (10, "X"),
        (9, "IX"),
        (5, "V"),
        (4, "IV"),
        (1, "I"),
    ] {
        while value >= unit {
            numeral.push_str(symbol);
            value -= unit;
        }
    }
    Some(numeral)
}

pub(super) fn parse_numbering(
    bytes: &[u8],
    control: &WorkControl,
) -> Result<Numbering, SafetyError> {
    let mut reader = Reader::from_reader(Cursor::new(bytes));
    let mut numbering = Numbering::default();
    let mut abstract_num = None::<(String, BTreeMap<u8, ListLevel>)>;
    let mut instance = None::<(String, NumberingInstance)>;
    let mut override_level = None::<u8>;
    let mut level = None::<(u8, ListLevel)>;
    let mut buffer = Vec::new();
    loop {
        control.checkpoint()?;
        match next_event(&mut reader, &mut buffer).map_err(xml_error)? {
            Event::Start(element) if named(element.name().as_ref(), "numPicBullet") => {
                skip_element(&mut reader, element.name().as_ref())?;
            }
            Event::Start(element) if named(element.name().as_ref(), "abstractNum") => {
                let id = attributes(&element)?.get("abstractNumId").cloned();
                abstract_num = id.map(|id| (id, BTreeMap::new()));
            }
            Event::End(element) if named(element.name().as_ref(), "abstractNum") => {
                if let Some((id, levels)) = abstract_num.take() {
                    numbering.abstracts.insert(id, levels);
                }
            }
            Event::Start(element) if named(element.name().as_ref(), "num") => {
                let id = attributes(&element)?.get("numId").cloned();
                instance = id.map(|id| (id, NumberingInstance::default()));
            }
            Event::End(element) if named(element.name().as_ref(), "num") => {
                if let Some((id, definition)) = instance.take() {
                    numbering.instances.insert(id, definition);
                }
            }
            Event::Empty(element) | Event::Start(element)
                if named(element.name().as_ref(), "abstractNumId") =>
            {
                let id = attributes(&element)?.get("val").cloned();
                if let Some((_, definition)) = &mut instance {
                    definition.abstract_id = id;
                }
            }
            Event::Start(element) if named(element.name().as_ref(), "lvlOverride") => {
                override_level = list_level(&attributes(&element)?, "ilvl");
            }
            Event::End(element) if named(element.name().as_ref(), "lvlOverride") => {
                override_level = None;
            }
            Event::Empty(element) | Event::Start(element)
                if named(element.name().as_ref(), "startOverride") =>
            {
                let start = list_number(&attributes(&element)?);
                if let (Some((_, definition)), Some(override_level), Some(start)) =
                    (&mut instance, override_level, start)
                {
                    definition.starts.insert(override_level, start);
                }
            }
            Event::Start(element) if named(element.name().as_ref(), "lvl") => {
                level = list_level(&attributes(&element)?, "ilvl")
                    .map(|index| (index, ListLevel::default()));
            }
            Event::End(element) if named(element.name().as_ref(), "lvl") => {
                if let Some((index, definition)) = level.take() {
                    match (&mut abstract_num, &mut instance) {
                        (Some((_, levels)), _) => {
                            levels.insert(index, definition);
                        }
                        (None, Some((_, overridden))) if override_level == Some(index) => {
                            overridden.levels.insert(index, definition);
                        }
                        _ => {}
                    }
                }
            }
            Event::Empty(element) | Event::Start(element) if level.is_some() => {
                let name = local_name(element.name().as_ref()).to_owned();
                let attributes = attributes(&element)?;
                if let Some((_, definition)) = &mut level {
                    match name.as_str() {
                        "start" => definition.start = list_number(&attributes),
                        "numFmt" => definition.format = attributes.get("val").cloned(),
                        "lvlText" => definition.text = attributes.get("val").cloned(),
                        "lvlRestart" => definition.restart = list_number(&attributes),
                        "ind" => {
                            definition.indent = attributes
                                .get("left")
                                .or_else(|| attributes.get("start"))
                                .and_then(|twips| twips.parse().ok())
                        }
                        "lvlPicBulletId" => definition.unsupported = true,
                        "isLgl" => definition.unsupported |= enabled(&attributes),
                        _ => {}
                    }
                }
            }
            Event::Eof => break,
            _ => {}
        }
        buffer.clear();
    }
    Ok(numbering)
}

pub(super) fn list_level(attributes: &BTreeMap<String, String>, name: &str) -> Option<u8> {
    attributes
        .get(name)
        .and_then(|value| value.parse::<u8>().ok())
        .filter(|level| usize::from(*level) < LIST_LEVELS)
}

pub(super) fn list_number(attributes: &BTreeMap<String, String>) -> Option<u32> {
    attributes
        .get("val")
        .and_then(|value| value.parse::<u32>().ok())
}

pub(super) fn list_enabled(num_id: &str) -> bool {
    num_id.parse::<u64>().is_ok_and(|id| id > 0)
}
