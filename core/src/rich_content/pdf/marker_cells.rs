use super::layout::is_bullet_marker;
use super::ruled_tables::{merged, RuleLine, LINE_GAP};
use super::*;
use std::collections::{BTreeMap, HashMap, HashSet};

const DASHES: [&str; 4] = ["-", "\u{2010}", "\u{2013}", "\u{2014}"];
const LIST_GAP_EM: i64 = 4;

type Place = (usize, i64);

pub(super) struct MarkerCells {
    after_a_piece: HashSet<usize>,
    beside_a_marker: HashSet<usize>,
    in_a_row: HashSet<usize>,
    first_columns: HashSet<(Place, Place)>,
    later_columns: HashSet<(Place, Place)>,
    bucket: i64,
    dividers: HashMap<usize, i64>,
}

fn bottom(item: &TextItem) -> i64 {
    item.y_emu.saturating_add(item.height_emu)
}

fn right(item: &TextItem) -> i64 {
    item.x_emu.saturating_add(item.width_emu)
}

fn is_list_label(item: &TextItem, column: usize) -> bool {
    let trimmed = item.text.trim();
    let label = trimmed.trim_matches(['(', ')', '.']);
    let numbers = |also: &[u8]| {
        label
            .bytes()
            .all(|byte| byte.is_ascii_digit() || byte == b'.' || also.contains(&byte))
    };
    trimmed.ends_with(':')
        || label.len() < trimmed.len()
            && label.len() <= 3
            && (label.chars().count() == 1 || numbers(b"ivxIVX"))
        || column == 0 && (trimmed.chars().count() == 1 || numbers(b""))
}

impl MarkerCells {
    pub(super) fn of(text: &[TextItem], rules: &[Rule]) -> Self {
        let mut heights: Vec<i64> = text
            .iter()
            .filter(|item| is_bullet_marker(item))
            .map(|item| item.height_emu)
            .collect();
        heights.sort_unstable();
        let mut cells = Self {
            after_a_piece: HashSet::new(),
            beside_a_marker: HashSet::new(),
            in_a_row: HashSet::new(),
            first_columns: HashSet::new(),
            later_columns: HashSet::new(),
            bucket: heights
                .get(heights.len() / 2)
                .map_or(1, |height| (height / 2).max(1)),
            dividers: dividers(text, rules),
        };
        if heights.is_empty() {
            return cells;
        }
        let mut by_baseline: Vec<(i64, usize)> = text
            .iter()
            .enumerate()
            .map(|(index, item)| (bottom(item), index))
            .collect();
        by_baseline.sort_unstable();
        for line in by_baseline.chunk_by(|(above, item), (below, _)| {
            below.abs_diff(*above) <= (text[*item].height_emu / 4).unsigned_abs()
        }) {
            let mut line: Vec<usize> = line.iter().map(|(_, index)| *index).collect();
            line.sort_by_key(|&index| text[index].x_emu);
            if line.len() > 2 {
                cells.in_a_row.extend(&line);
            }
            for (column, pair) in line.windows(2).enumerate() {
                cells.note(text, pair[0], pair[1], column);
            }
        }
        cells
    }

    fn note(&mut self, text: &[TextItem], left: usize, right: usize, column: usize) {
        let marked = is_bullet_marker(&text[right]);
        if marked {
            self.beside_a_marker.insert(left);
        }
        self.after_a_piece.insert(right);
        if is_bullet_marker(&text[left]) {
            self.beside_a_marker.insert(right);
            return;
        }
        if self.in_a_row.contains(&left) && !marked && !is_list_label(&text[left], column) {
            let ends = self.places(&text[right]);
            let pairs = self
                .places(&text[left])
                .into_iter()
                .flat_map(|start| ends.map(|end| (start, end)));
            if column == 0 {
                self.first_columns.extend(pairs);
            } else {
                self.later_columns.extend(pairs);
            }
        }
    }

    fn places(&self, item: &TextItem) -> [Place; 3] {
        let middle = item.x_emu.saturating_add(item.width_emu / 2);
        [(0, item.x_emu), (1, middle), (2, right(item))]
            .map(|(edge, at)| (edge, at.div_euclid(self.bucket)))
    }

    fn share_columns(&self, marker: &TextItem, item: &TextItem, in_a_row: bool) -> bool {
        let near = |(edge, at): Place| [-1, 0, 1].map(|by| (edge, at.saturating_add(by)));
        let item = self.places(item).map(near);
        self.places(marker).into_iter().flat_map(near).any(|start| {
            item.iter().flatten().any(|end| {
                let pair = (start, *end);
                self.later_columns.contains(&pair) || in_a_row && self.first_columns.contains(&pair)
            })
        })
    }

    pub(super) fn hold(&self, text: &[TextItem], marker: usize, target: usize) -> bool {
        let (glyph, item) = (&text[marker], &text[target]);
        let gap = item.x_emu.saturating_sub(right(glyph));
        let indent = glyph
            .height_emu
            .max(item.height_emu)
            .saturating_mul(LIST_GAP_EM);
        let no_value =
            DASHES.contains(&glyph.text.trim()) && !item.text.chars().any(char::is_alphabetic);
        self.dividers
            .get(&marker)
            .is_some_and(|divider| *divider <= item.x_emu)
            || self.beside_a_marker.contains(&marker)
            || self.after_a_piece.contains(&marker) && (gap > indent || no_value)
            || self.share_columns(glyph, item, self.in_a_row.contains(&marker))
    }
}

enum Sweep {
    Open(RuleLine),
    Marker(usize),
    Close(i64),
}

fn border_one_grid(left: &RuleLine, right: &RuleLine) -> bool {
    left.from.abs_diff(right.from) <= LINE_GAP.unsigned_abs()
        || left.to.abs_diff(right.to) <= LINE_GAP.unsigned_abs()
}

fn dividers(text: &[TextItem], rules: &[Rule]) -> HashMap<usize, i64> {
    let mut events: Vec<(i64, u8, Sweep)> = Vec::new();
    for line in merged(rules, RuleAxis::Vertical) {
        events.push((line.from, 0, Sweep::Open(line)));
        events.push((line.to, 2, Sweep::Close(line.at)));
    }
    for (index, item) in text.iter().enumerate() {
        if is_bullet_marker(item) {
            let middle = item.y_emu.saturating_add(item.height_emu / 2);
            events.push((middle, 1, Sweep::Marker(index)));
        }
    }
    events.sort_by_key(|(at, order, _)| (*at, *order));
    let mut open: BTreeMap<i64, RuleLine> = BTreeMap::new();
    let mut dividers = HashMap::new();
    for (_, _, event) in events {
        match event {
            Sweep::Open(line) => {
                open.insert(line.at, line);
            }
            Sweep::Close(at) => {
                open.remove(&at);
            }
            Sweep::Marker(index) => {
                let item = &text[index];
                let before = open.range(..=item.x_emu).next_back();
                let after = open.range(right(item)..).next();
                if let (Some((_, before)), Some((at, after))) = (before, after) {
                    if border_one_grid(before, after) {
                        dividers.insert(index, *at);
                    }
                }
            }
        }
    }
    dividers
}
