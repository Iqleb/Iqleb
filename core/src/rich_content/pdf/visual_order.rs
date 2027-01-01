use crate::rich_content::bidi::{
    first_strong_direction, is_rtl_nonspacing_mark, is_strong_ltr, is_strong_rtl,
};
use crate::rich_content::model::TextDirection;

const MAX_REORDERED_CHARACTERS: usize = 1 << 16;
const MAX_BRACKET_DEPTH: usize = 63;
const MAX_EXPLICIT_LEVEL: u8 = 125;

const MIRRORED_PAIRS: [(char, char); 6] = [
    ('(', ')'),
    ('[', ']'),
    ('{', '}'),
    ('<', '>'),
    ('\u{00ab}', '\u{00bb}'),
    ('\u{2039}', '\u{203a}'),
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Class {
    L,
    R,
    Al,
    En,
    An,
    Es,
    Et,
    Cs,
    Nsm,
    On,
}

fn classify(character: char) -> Class {
    let code = character as u32;
    match character {
        '0'..='9' | '\u{06f0}'..='\u{06f9}' | '\u{ff10}'..='\u{ff19}' => Class::En,
        '\u{0660}'..='\u{0669}' | '\u{066b}' | '\u{066c}' => Class::An,
        '+' | '-' | '\u{2212}' => Class::Es,
        '#' | '$' | '%' | '\u{00a2}'..='\u{00a5}' | '\u{00b0}' | '\u{00b1}' => Class::Et,
        '\u{2030}'..='\u{2034}' | '\u{20a0}'..='\u{20cf}' => Class::Et,
        ',' | '.' | '/' | ':' | '\u{00a0}' | '\u{060c}' | '\u{202f}' | '\u{2044}' => Class::Cs,
        _ if is_rtl_nonspacing_mark(character)
            || ((0x0300..=0x036f).contains(&code) && !character.is_alphabetic()) =>
        {
            Class::Nsm
        }
        _ if is_strong_rtl(character) => {
            if matches!(code, 0x0600..=0x07bf | 0x0860..=0x08ff | 0xfb50..=0xfdff | 0xfe70..=0xfeff | 0x1ee00..=0x1eeff)
            {
                Class::Al
            } else {
                Class::R
            }
        }
        _ if is_strong_ltr(character) => Class::L,
        _ => Class::On,
    }
}

pub(super) fn mirror(character: char) -> char {
    bracket_partner(character).unwrap_or(character)
}

pub(super) fn is_mirrored_bracket(character: char) -> bool {
    bracket_partner(character).is_some()
}

fn nests(sequence: impl Iterator<Item = char>, open: char, close: char) -> bool {
    let mut depth = 0usize;
    for character in sequence {
        if character == open {
            depth += 1;
        } else if character == close {
            if depth == 0 {
                return false;
            }
            depth -= 1;
        }
    }
    depth == 0
}

fn bracket_partner(character: char) -> Option<char> {
    MIRRORED_PAIRS.iter().find_map(|&(open, close)| {
        if character == open {
            Some(close)
        } else if character == close {
            Some(open)
        } else {
            None
        }
    })
}

fn resolve_brackets(characters: &[char], classes: &mut [Class], base: Class, sos: Class) {
    let mut stack: Vec<usize> = Vec::new();
    let mut pairs: Vec<(usize, usize)> = Vec::new();
    for (index, character) in characters.iter().enumerate() {
        let Some(partner) = bracket_partner(*character) else {
            continue;
        };
        if let Some(depth) = stack.iter().rposition(|&open| characters[open] == partner) {
            pairs.push((stack[depth], index));
            stack.truncate(depth);
        } else if stack.len() < MAX_BRACKET_DEPTH {
            stack.push(index);
        }
    }
    pairs.sort_unstable();
    for (open, close) in pairs {
        let closing_first = MIRRORED_PAIRS
            .iter()
            .any(|&(_, closing)| closing == characters[open]);
        let direction = |class: &Class| match class {
            Class::L => Some(Class::L),
            Class::R | Class::En | Class::An => Some(Class::R),
            _ => None,
        };
        let inside: Vec<Class> = classes[open + 1..close]
            .iter()
            .filter_map(direction)
            .collect();
        let resolved = if closing_first && base == Class::R {
            Some(Class::R)
        } else if inside.contains(&base) {
            Some(base)
        } else if inside.is_empty() {
            None
        } else {
            Some(
                classes[..open]
                    .iter()
                    .rev()
                    .find_map(direction)
                    .unwrap_or(sos),
            )
        };
        if let Some(class) = resolved {
            classes[open] = class;
            classes[close] = class;
        }
    }
}

fn is_strong(class: Class) -> bool {
    matches!(class, Class::L | Class::R | Class::Al)
}

fn resolve_weak(classes: &mut [Class], sos: Class) {
    for index in 0..classes.len() {
        if classes[index] == Class::Nsm {
            classes[index] = if index == 0 { sos } else { classes[index - 1] };
        }
    }
    let mut last_strong = sos;
    for class in classes.iter_mut() {
        match *class {
            Class::L | Class::R | Class::Al => last_strong = *class,
            Class::En if last_strong == Class::Al => *class = Class::An,
            _ => {}
        }
    }
    for class in classes.iter_mut() {
        if *class == Class::Al {
            *class = Class::R;
        }
    }
    let mut index = 1;
    while index + 1 < classes.len() {
        let (before, after) = (classes[index - 1], classes[index + 1]);
        match classes[index] {
            Class::Es | Class::Cs if before == Class::En && after == Class::En => {
                classes[index] = Class::En;
            }
            Class::Cs if before == Class::An && after == Class::An => classes[index] = Class::An,
            _ => {}
        }
        index += 1;
    }
    let mut index = 0;
    while index < classes.len() {
        if classes[index] != Class::Et {
            index += 1;
            continue;
        }
        let end = index
            + classes[index..]
                .iter()
                .take_while(|class| **class == Class::Et)
                .count();
        let touches_number =
            (index > 0 && classes[index - 1] == Class::En) || classes.get(end) == Some(&Class::En);
        let resolved = if touches_number { Class::En } else { Class::On };
        classes[index..end].fill(resolved);
        index = end;
    }
    for class in classes.iter_mut() {
        if matches!(*class, Class::Es | Class::Cs) {
            *class = Class::On;
        }
    }
    let mut last_strong = sos;
    for class in classes.iter_mut() {
        match *class {
            Class::L | Class::R => last_strong = *class,
            Class::En if last_strong == Class::L => *class = Class::L,
            _ => {}
        }
    }
}

fn resolve_neutral(classes: &mut [Class], sos: Class, eos: Class, base: Class) {
    let direction = |class: Class| match class {
        Class::L => Class::L,
        _ => Class::R,
    };
    let mut index = 0;
    while index < classes.len() {
        if classes[index] != Class::On {
            index += 1;
            continue;
        }
        let end = index
            + classes[index..]
                .iter()
                .take_while(|class| **class == Class::On)
                .count();
        let before = if index == 0 {
            sos
        } else {
            direction(classes[index - 1])
        };
        let after = classes.get(end).map_or(eos, |class| direction(*class));
        classes[index..end].fill(if before == after { before } else { base });
        index = end;
    }
}

fn level(class: Class, embedding: u8) -> u8 {
    match (class, embedding % 2) {
        (Class::L, 0) => embedding,
        (Class::R, 1) => embedding,
        (Class::R, _) => embedding + 1,
        _ => embedding + 2 - embedding % 2,
    }
}

fn is_removed(character: char) -> bool {
    matches!(character, '\u{202a}'..='\u{202e}')
}

fn is_initiator(character: char) -> bool {
    matches!(character, '\u{2066}'..='\u{2068}')
}

fn next_level(level: u8, right_to_left: bool) -> u8 {
    if right_to_left {
        (level + 1) | 1
    } else {
        (level + 2) & !1
    }
}

fn direction_of(level: u8) -> Class {
    if level % 2 == 1 {
        Class::R
    } else {
        Class::L
    }
}

fn match_isolates(characters: &[char]) -> Vec<Option<usize>> {
    let mut matching = vec![None; characters.len().min(MAX_REORDERED_CHARACTERS)];
    let mut open = Vec::new();
    for (index, character) in characters.iter().enumerate() {
        match character {
            '\u{2066}'..='\u{2068}' => open.push(index),
            '\u{2069}' => {
                if let Some(initiator) = open.pop() {
                    matching[initiator] = Some(index);
                    matching[index] = Some(initiator);
                }
            }
            _ => {}
        }
    }
    matching
}

fn isolate_reads_right_to_left(
    characters: &[char],
    classes: &[Class],
    matching: &[Option<usize>],
    initiator: usize,
) -> bool {
    let end = matching[initiator].unwrap_or(characters.len());
    let mut index = initiator + 1;
    while index < end {
        if is_initiator(characters[index]) {
            index = matching[index].map_or(end, |closing| closing + 1);
            continue;
        }
        if is_strong(classes[index]) {
            return classes[index] != Class::L;
        }
        index += 1;
    }
    false
}

#[derive(Clone, Copy)]
struct Entry {
    level: u8,
    forced: Option<Class>,
    isolate: bool,
}

fn explicit_levels(
    characters: &[char],
    classes: &mut [Class],
    matching: &[Option<usize>],
    base_level: u8,
) -> Vec<u8> {
    let mut levels = vec![base_level; characters.len().min(MAX_REORDERED_CHARACTERS)];
    let mut stack = vec![Entry {
        level: base_level,
        forced: None,
        isolate: false,
    }];
    let (mut overflow_isolates, mut overflow_embeddings, mut valid_isolates) = (0usize, 0usize, 0);
    for (index, &character) in characters.iter().enumerate() {
        let top = stack[stack.len() - 1];
        levels[index] = top.level;
        match character {
            '\u{202a}' | '\u{202b}' | '\u{202d}' | '\u{202e}' => {
                let level = next_level(top.level, matches!(character, '\u{202b}' | '\u{202e}'));
                if level <= MAX_EXPLICIT_LEVEL && overflow_isolates == 0 && overflow_embeddings == 0
                {
                    stack.push(Entry {
                        level,
                        forced: match character {
                            '\u{202d}' => Some(Class::L),
                            '\u{202e}' => Some(Class::R),
                            _ => None,
                        },
                        isolate: false,
                    });
                } else if overflow_isolates == 0 {
                    overflow_embeddings += 1;
                }
            }
            '\u{202c}' => {
                if overflow_isolates > 0 {
                } else if overflow_embeddings > 0 {
                    overflow_embeddings -= 1;
                } else if !top.isolate && stack.len() > 1 {
                    stack.pop();
                }
            }
            '\u{2066}'..='\u{2068}' => {
                if let Some(forced) = top.forced {
                    classes[index] = forced;
                }
                let right_to_left = character == '\u{2067}'
                    || (character == '\u{2068}'
                        && isolate_reads_right_to_left(characters, classes, matching, index));
                let level = next_level(top.level, right_to_left);
                if level <= MAX_EXPLICIT_LEVEL && overflow_isolates == 0 && overflow_embeddings == 0
                {
                    valid_isolates += 1;
                    stack.push(Entry {
                        level,
                        forced: None,
                        isolate: true,
                    });
                } else {
                    overflow_isolates += 1;
                }
            }
            '\u{2069}' => {
                if overflow_isolates > 0 {
                    overflow_isolates -= 1;
                } else if valid_isolates > 0 {
                    overflow_embeddings = 0;
                    while !stack[stack.len() - 1].isolate {
                        stack.pop();
                    }
                    stack.pop();
                    valid_isolates -= 1;
                }
                let top = stack[stack.len() - 1];
                levels[index] = top.level;
                if let Some(forced) = top.forced {
                    classes[index] = forced;
                }
            }
            _ => {
                if let Some(forced) = top.forced {
                    classes[index] = forced;
                }
            }
        }
    }
    levels
}

fn isolating_sequences(
    characters: &[char],
    kept: &[usize],
    levels: &[u8],
    matching: &[Option<usize>],
) -> Vec<Vec<usize>> {
    let mut runs: Vec<(usize, usize)> = Vec::new();
    let mut run_at_start = vec![None; characters.len().min(MAX_REORDERED_CHARACTERS)];
    let mut ends_run = vec![false; characters.len().min(MAX_REORDERED_CHARACTERS)];
    let mut begin = 0;
    while begin < kept.len() {
        let level = levels[kept[begin]];
        let end = begin
            + kept[begin..]
                .iter()
                .take_while(|&&index| levels[index] == level)
                .count();
        run_at_start[kept[begin]] = Some(runs.len());
        ends_run[kept[end - 1]] = true;
        runs.push((begin, end));
        begin = end;
    }
    let continues = |first: usize| {
        characters[first] == '\u{2069}'
            && matching[first].is_some_and(|initiator| ends_run[initiator])
    };
    let mut sequences = Vec::new();
    for (run, &(begin, end)) in runs.iter().enumerate() {
        if continues(kept[begin]) {
            continue;
        }
        let mut sequence: Vec<usize> = kept[begin..end].to_vec();
        let mut last = run;
        loop {
            let tail = runs[last].1 - 1;
            let next = matching[kept[tail]]
                .filter(|_| is_initiator(characters[kept[tail]]))
                .and_then(|closing| run_at_start[closing]);
            let Some(next) = next else { break };
            sequence.extend_from_slice(&kept[runs[next].0..runs[next].1]);
            last = next;
        }
        sequences.push(sequence);
    }
    sequences
}

fn reverse_runs(order: &mut [usize], levels: &[u8], at_least: u8) {
    let mut index = 0;
    while index < order.len() {
        if levels[order[index]] < at_least {
            index += 1;
            continue;
        }
        let end = index
            + order[index..]
                .iter()
                .take_while(|position| levels[**position] >= at_least)
                .count();
        order[index..end].reverse();
        index = end;
    }
}

struct Reordering {
    characters: Vec<char>,
    levels: Vec<u8>,
    order: Vec<usize>,
}

enum Analysis {
    Verbatim,
    Reordered(Reordering),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Storage {
    Logical,
    Mirrored,
    Both,
    Neither,
}

impl Reordering {
    fn swapped_character(&self, position: usize) -> char {
        let character = self.characters[position];
        if self.levels[position] % 2 == 1 {
            mirror(character)
        } else {
            character
        }
    }

    fn storage(&self, open: char, close: char) -> Storage {
        let ordered = self.order.iter().map(|&position| self.characters[position]);
        let swapped = self
            .order
            .iter()
            .map(|&position| self.swapped_character(position));
        match (nests(ordered, open, close), nests(swapped, open, close)) {
            (true, false) => Storage::Logical,
            (false, true) => Storage::Mirrored,
            (true, true) => Storage::Both,
            (false, false) => Storage::Neither,
        }
    }

    fn lone_brackets(&self) -> [Option<bool>; MIRRORED_PAIRS.len()] {
        let mut lone = [None; MIRRORED_PAIRS.len()];
        for (slot, &(open, close)) in lone.iter_mut().zip(&MIRRORED_PAIRS) {
            let mut found = self
                .characters
                .iter()
                .zip(&self.levels)
                .filter(|(character, _)| **character == open || **character == close);
            if let (Some((character, level)), None) = (found.next(), found.next()) {
                if level % 2 == 1 {
                    *slot = Some(*character == open);
                }
            }
        }
        lone
    }

    fn finish(self, right_aligned: bool, logical_brackets: bool) -> (String, TextDirection) {
        let kept: Vec<(char, char)> = MIRRORED_PAIRS
            .into_iter()
            .filter(|&(open, close)| match self.storage(open, close) {
                Storage::Logical => true,
                Storage::Neither => logical_brackets,
                Storage::Mirrored | Storage::Both => false,
            })
            .collect();
        let reordered: String = self
            .order
            .into_iter()
            .filter(|&position| !matches!(self.characters[position], '\u{2066}'..='\u{2069}'))
            .map(|position| {
                let character = self.characters[position];
                let stored_logically = kept
                    .iter()
                    .any(|&(open, close)| character == open || character == close);
                if self.levels[position] % 2 == 1 && !stored_logically {
                    mirror(character)
                } else {
                    character
                }
            })
            .collect();
        let direction = if right_aligned {
            TextDirection::RightToLeft
        } else {
            let isolated = self
                .characters
                .iter()
                .any(|character| matches!(character, '\u{2066}'..='\u{2069}'));
            if isolated {
                first_strong_direction(&self.characters.iter().collect::<String>())
            } else {
                first_strong_direction(&reordered)
            }
        };
        (reordered, direction)
    }
}

fn analyse(text: &str, right_aligned: bool) -> Option<Analysis> {
    if text.chars().nth(MAX_REORDERED_CHARACTERS).is_some() {
        return None;
    }
    let characters: Vec<char> = text.chars().collect();
    let mut classes: Vec<Class> = characters.iter().map(|c| classify(*c)).collect();
    let has_letter = characters.iter().zip(&classes).any(|(character, class)| {
        matches!(class, Class::R | Class::Al) && !matches!(character, '\u{200f}' | '\u{061c}')
    });
    if !has_letter {
        return None;
    }
    let strong_count = classes.iter().filter(|class| is_strong(**class)).count();
    let mut marked = (0..characters.len().min(MAX_REORDERED_CHARACTERS))
        .filter(|&index| !characters[index].is_whitespace() && classes[index] != Class::Nsm);
    if let (1, Some(first), Some(second)) = (strong_count, marked.next(), marked.next()) {
        let letter_leads_before_a_space = is_strong(classes[first])
            && characters[first + 1..second]
                .iter()
                .any(|character| character.is_whitespace());
        if !letter_leads_before_a_space {
            return Some(Analysis::Verbatim);
        }
    }
    let mut strong = classes.iter().copied().filter(|class| is_strong(*class));
    let first = strong.next()?;
    let last = strong.next_back().unwrap_or(first);
    let right_to_left = right_aligned || (first != Class::L && last != Class::L);
    let base_level = u8::from(right_to_left);
    let matching = match_isolates(&characters);
    let mut levels = explicit_levels(&characters, &mut classes, &matching, base_level);
    let kept: Vec<usize> = (0..characters.len().min(MAX_REORDERED_CHARACTERS))
        .filter(|&index| !is_removed(characters[index]))
        .collect();
    let level_before = |position: usize| {
        position
            .checked_sub(1)
            .map_or(base_level, |before| levels[kept[before]])
    };
    let level_after = |position: usize| {
        kept.get(position + 1)
            .map_or(base_level, |&after| levels[after])
    };
    let mut resolved = levels.clone();
    for sequence in isolating_sequences(&characters, &kept, &levels, &matching) {
        let embedding = levels[sequence[0]];
        let first = kept.partition_point(|&index| index < sequence[0]);
        let last = kept.partition_point(|&index| index < sequence[sequence.len() - 1]);
        let ends_open = is_initiator(characters[sequence[sequence.len() - 1]]);
        let sos = direction_of(embedding.max(level_before(first)));
        let eos = direction_of(embedding.max(if ends_open {
            base_level
        } else {
            level_after(last)
        }));
        let own: Vec<char> = sequence.iter().map(|&index| characters[index]).collect();
        let mut own_classes: Vec<Class> = sequence.iter().map(|&index| classes[index]).collect();
        resolve_weak(&mut own_classes, sos);
        resolve_brackets(&own, &mut own_classes, direction_of(embedding), sos);
        resolve_neutral(&mut own_classes, sos, eos, direction_of(embedding));
        for (&index, class) in sequence.iter().zip(&own_classes) {
            resolved[index] = level(*class, embedding);
        }
    }
    levels = resolved;
    for index in (0..characters.len()).rev() {
        if is_removed(characters[index]) {
            continue;
        }
        if !characters[index].is_whitespace() {
            break;
        }
        levels[index] = base_level;
    }
    let mut order = kept;
    let highest = order.iter().map(|&index| levels[index]).max().unwrap_or(0);
    let lowest_odd = order
        .iter()
        .map(|&index| levels[index])
        .filter(|level| level % 2 == 1)
        .min()
        .unwrap_or(highest + 1);
    for at_least in (lowest_odd..=highest).rev() {
        reverse_runs(&mut order, &levels, at_least);
    }
    Some(Analysis::Reordered(Reordering {
        characters,
        levels,
        order,
    }))
}

pub(super) fn logical_bracket_storage<'a>(lines: impl Iterator<Item = (&'a str, bool)>) -> bool {
    let mut logical = 0usize;
    let mut mirrored = 0usize;
    let mut previous = [None; MIRRORED_PAIRS.len()];
    for (text, right_aligned) in lines {
        let Some(Analysis::Reordered(reordering)) = analyse(text, right_aligned) else {
            previous = [None; MIRRORED_PAIRS.len()];
            continue;
        };
        for &(open, close) in &MIRRORED_PAIRS {
            match reordering.storage(open, close) {
                Storage::Logical => logical += 1,
                Storage::Mirrored => mirrored += 1,
                Storage::Both | Storage::Neither => {}
            }
        }
        let lone = reordering.lone_brackets();
        for (before, now) in previous.iter().zip(&lone) {
            if let (Some(before), Some(now)) = (before, now) {
                if before != now {
                    if *before {
                        logical += 1;
                    } else {
                        mirrored += 1;
                    }
                }
            }
        }
        previous = lone;
    }
    logical > mirrored
}

pub(super) fn logical_order(
    text: &str,
    right_aligned: bool,
    logical_brackets: bool,
) -> Option<(String, TextDirection)> {
    Some(match analyse(text, right_aligned)? {
        Analysis::Verbatim => (text.to_string(), TextDirection::LeftToRight),
        Analysis::Reordered(reordering) => reordering.finish(right_aligned, logical_brackets),
    })
}
