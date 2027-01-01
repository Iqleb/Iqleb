use super::tags::Role;
use super::*;
use crate::rich_content::{HeadingLevel, ListItem, Run};

const SIZE_STEP_EMU: i64 = 6_350;
const MAX_HEADING_CHARS: usize = 120;
const MAX_HEADING_LEVELS: usize = 3;
const LAST_LIST_LEVEL: u8 = 8;
pub(in crate::rich_content::pdf) const SYMBOL_BULLETS: [char; 5] =
    ['\u{F0B7}', '\u{F0A7}', '\u{F076}', '\u{F0D8}', '\u{F0FC}'];
pub(in crate::rich_content::pdf) const BULLETS: [char; 12] = [
    '•', '◦', '▪', '-', '–', '—', '·', '\u{F0B7}', '\u{F0A7}', '\u{F076}', '\u{F0D8}', '\u{F0FC}',
];

enum Action {
    Drop,
    Merge(usize),
    Heading(HeadingLevel),
    Item(ListItem, usize),
}

pub(in crate::rich_content::pdf) fn infer_outline(
    pages: &mut [DocumentPage],
    lines: &[Vec<Line>],
    tagged: bool,
) {
    let texts: Vec<Vec<String>> = pages
        .iter()
        .zip(lines)
        .map(|(page, lines)| {
            lines
                .iter()
                .map(|line| line_text(page, line.element))
                .collect()
        })
        .collect();
    let actions = if tagged {
        lines
            .iter()
            .zip(&texts)
            .map(|(lines, texts)| tagged_actions(lines, texts))
            .collect()
    } else {
        untagged_actions(lines, &texts)
    };
    for (page, actions) in pages.iter_mut().zip(actions) {
        apply(page, actions);
    }
}

fn line_text(page: &DocumentPage, element: usize) -> String {
    match &page.content {
        DocumentPageContent::Semantic(elements) => match &elements[element].content {
            PageElementContent::Paragraph(paragraph) => {
                paragraph.runs.iter().map(|run| run.text.as_str()).collect()
            }
            _ => String::new(),
        },
        DocumentPageContent::ImageFallback(_) => String::new(),
    }
}

fn join_runs(target: &mut Vec<Run>, source: Vec<Run>) {
    let mut source = source.into_iter().peekable();
    let joined = match (target.last(), source.peek()) {
        (Some(last), Some(first)) => last.link.is_some() && last.link == first.link,
        _ => false,
    };
    if joined {
        if let Some(last) = target.last_mut() {
            last.text.push(' ');
        }
    } else if let Some(last) = target.last_mut().filter(|last| last.link.is_none()) {
        last.text.push(' ');
    } else if let Some(first) = source.peek_mut().filter(|first| first.link.is_none()) {
        first.text.insert(0, ' ');
    } else if let Some(last) = target.last() {
        target.push(Run {
            text: " ".to_owned(),
            link: None,
            ..last.clone()
        });
    }
    for run in source {
        match target.last_mut() {
            Some(last)
                if last.link.is_some()
                    && last.link == run.link
                    && last.style == run.style
                    && last.image.is_none()
                    && run.image.is_none() =>
            {
                last.text.push_str(&run.text);
            }
            _ => target.push(run),
        }
    }
}

fn cut_prefix(runs: &mut Vec<Run>, mut cut: usize) {
    while cut > 0 && !runs.is_empty() {
        if runs[0].text.len() <= cut {
            cut -= runs.remove(0).text.len();
        } else {
            runs[0].text.drain(..cut);
            cut = 0;
        }
    }
}

fn heading_level(level: u8) -> HeadingLevel {
    match level {
        1 => HeadingLevel::Level1,
        2 => HeadingLevel::Level2,
        3 => HeadingLevel::Level3,
        4 => HeadingLevel::Level4,
        5 => HeadingLevel::Level5,
        _ => HeadingLevel::Level6,
    }
}

fn marker_number(token: &str) -> Option<Option<u32>> {
    let mut characters = token.chars();
    if let (Some(glyph), None) = (characters.next(), characters.next()) {
        if BULLETS.contains(&glyph) {
            return Some(None);
        }
    }
    let digits = token
        .strip_prefix('(')
        .and_then(|inner| inner.strip_suffix(')'))
        .or_else(|| token.strip_suffix(['.', ')']));
    if let Some(digits) = digits.filter(|digits| (1..=3).contains(&digits.len())) {
        if digits.bytes().all(|byte| byte.is_ascii_digit()) {
            return digits.parse().ok().map(Some);
        }
    }
    match token.as_bytes() {
        [b'a'..=b'z', b'.' | b')'] => Some(None),
        _ => None,
    }
}

fn marker_text(token: &str) -> String {
    if token.starts_with(&SYMBOL_BULLETS[..]) {
        BULLETS[0].to_string()
    } else {
        token.to_owned()
    }
}

fn leading_marker(text: &str, level: u8) -> Option<(ListItem, usize)> {
    let (token, rest) = text.split_once(' ')?;
    let number = marker_number(token)?;
    let rest = rest.trim_start();
    (!rest.is_empty()).then(|| {
        (
            ListItem {
                level,
                number,
                marker: marker_text(token),
            },
            text.len() - rest.len(),
        )
    })
}

fn tagged_actions(lines: &[Line], texts: &[String]) -> BTreeMap<usize, Action> {
    let mut actions = BTreeMap::new();
    let mut index = 0;
    while index < lines.len() {
        let Some(tag) = lines[index].tag else {
            index += 1;
            continue;
        };
        let end = lines[index..]
            .iter()
            .position(|line| line.tag.is_none_or(|next| next.group != tag.group))
            .map_or(lines.len(), |length| index + length);
        let label = (tag.role == Role::Label && end - index > 1).then_some(index);
        let first = index + usize::from(label.is_some());
        let element = lines[first].element;
        match tag.role {
            Role::Heading(level) => {
                actions.insert(element, Action::Heading(heading_level(level)));
            }
            Role::Label | Role::Item => {
                let item = match label {
                    Some(label) => {
                        let token = texts[label].trim();
                        let number = marker_number(token).flatten();
                        Some((
                            ListItem {
                                level: tag.level,
                                number,
                                marker: marker_text(token),
                            },
                            0,
                        ))
                    }
                    None => leading_marker(&texts[first], tag.level),
                };
                let item = item.unwrap_or_else(|| {
                    let marker = BULLETS[0].to_string();
                    (
                        ListItem {
                            level: tag.level,
                            number: None,
                            marker,
                        },
                        0,
                    )
                });
                actions.insert(element, Action::Item(item.0, item.1));
            }
        }
        if let Some(label) = label {
            actions.insert(lines[label].element, Action::Drop);
        }
        for line in &lines[first + 1..end] {
            actions.insert(line.element, Action::Merge(element));
        }
        index = end;
    }
    actions
}

fn bucket(height_emu: i64) -> i64 {
    (height_emu + SIZE_STEP_EMU / 2) / SIZE_STEP_EMU
}

fn untagged_actions(lines: &[Vec<Line>], texts: &[Vec<String>]) -> Vec<BTreeMap<usize, Action>> {
    let mut weights = BTreeMap::<i64, usize>::new();
    for (lines, texts) in lines.iter().zip(texts) {
        for (line, text) in lines.iter().zip(texts) {
            *weights.entry(bucket(line.height_emu)).or_default() += text.chars().count();
        }
    }
    let Some((&body, _)) = weights
        .iter()
        .max_by_key(|(size, weight)| (**weight, -**size))
    else {
        return Vec::new();
    };
    let heading_sizes = |lines: &[Line], texts: &[String]| -> Vec<bool> {
        lines
            .iter()
            .zip(texts)
            .enumerate()
            .map(|(index, (line, text))| {
                let text = text.trim_end();
                let size = bucket(line.height_emu);
                let continues = |other: &Line| {
                    bucket(other.height_emu) == size
                        && (other.y_emu - line.y_emu).abs() <= 2 * line.height_emu
                };
                size * 5 >= body * 6
                    && (1..=MAX_HEADING_CHARS).contains(&text.chars().count())
                    && !text.ends_with('.')
                    && !index
                        .checked_sub(1)
                        .is_some_and(|before| continues(&lines[before]))
                    && !lines.get(index + 1).is_some_and(continues)
            })
            .collect()
    };
    let candidates: Vec<Vec<bool>> = lines
        .iter()
        .zip(texts)
        .map(|(lines, texts)| heading_sizes(lines, texts))
        .collect();
    let mut sizes: Vec<i64> = lines
        .iter()
        .zip(&candidates)
        .flat_map(|(lines, flags)| {
            lines
                .iter()
                .zip(flags)
                .filter(|(_, flag)| **flag)
                .map(|(line, _)| bucket(line.height_emu))
        })
        .collect();
    sizes.sort_unstable_by(|left, right| right.cmp(left));
    sizes.dedup();
    lines
        .iter()
        .zip(texts)
        .zip(&candidates)
        .map(|((lines, texts), flags)| {
            let mut actions = BTreeMap::new();
            for ((line, flag), _) in lines.iter().zip(flags).zip(texts) {
                let rank = sizes
                    .iter()
                    .position(|size| *size == bucket(line.height_emu));
                if let (true, Some(rank)) = (*flag, rank.filter(|rank| *rank < MAX_HEADING_LEVELS))
                {
                    actions.insert(line.element, Action::Heading(heading_level(rank as u8 + 1)));
                }
            }
            let marked: Vec<bool> = lines
                .iter()
                .zip(texts)
                .map(|(line, text)| {
                    !actions.contains_key(&line.element) && leading_marker(text, 0).is_some()
                })
                .collect();
            let mut stack: Vec<i64> = Vec::new();
            for index in 0..lines.len() {
                let neighbour = index.checked_sub(1).is_some_and(|before| marked[before])
                    || marked.get(index + 1).copied().unwrap_or(false);
                if !(marked[index] && neighbour) {
                    stack.clear();
                    continue;
                }
                let line = &lines[index];
                let slack = line.height_emu / 2;
                while stack.last().is_some_and(|x| line.x_emu < *x - slack) {
                    stack.pop();
                }
                if stack.last().is_none_or(|x| line.x_emu > *x + slack) {
                    stack.push(line.x_emu);
                }
                let level = (stack.len() as u8 - 1).min(LAST_LIST_LEVEL);
                if let Some((item, cut)) = leading_marker(&texts[index], level) {
                    actions.insert(line.element, Action::Item(item, cut));
                }
            }
            actions
        })
        .collect()
}

fn apply(page: &mut DocumentPage, mut actions: BTreeMap<usize, Action>) {
    let DocumentPageContent::Semantic(elements) = &mut page.content else {
        return;
    };
    let old = std::mem::take(elements);
    let mut placed = Vec::new();
    for (index, mut element) in old.into_iter().enumerate() {
        placed.push(elements.len());
        match actions.remove(&index) {
            Some(Action::Drop) => continue,
            Some(Action::Merge(target)) => {
                if let PageElementContent::Paragraph(paragraph) = element.content {
                    if let PageElementContent::Paragraph(target) =
                        &mut elements[placed[target]].content
                    {
                        join_runs(&mut target.runs, paragraph.runs);
                    }
                }
                continue;
            }
            Some(Action::Heading(level)) => {
                if let PageElementContent::Paragraph(paragraph) = &mut element.content {
                    paragraph.style.heading = Some(level);
                    paragraph.style.name = None;
                }
            }
            Some(Action::Item(item, cut)) => {
                if let PageElementContent::Paragraph(paragraph) = &mut element.content {
                    cut_prefix(&mut paragraph.runs, cut);
                    paragraph.list = Some(item);
                }
            }
            None => {}
        }
        element.reading_order = elements.len() as u32;
        elements.push(element);
    }
}
