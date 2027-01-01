use std::collections::{BTreeMap, BTreeSet};

use super::combining::is_combining;
use crate::rich_content::bidi::in_ranges;

pub(super) type Cell = Vec<String>;

pub(super) struct Table {
    pub rows: Vec<Vec<Cell>>,
    pub simplified: bool,
}

const WIDE_RANGES: [(u32, u32); 83] = [
    (0x1100, 0x115f),
    (0x231a, 0x231b),
    (0x2329, 0x232a),
    (0x23e9, 0x23ec),
    (0x23f0, 0x23f0),
    (0x23f3, 0x23f3),
    (0x25fd, 0x25fe),
    (0x2614, 0x2615),
    (0x2630, 0x2637),
    (0x2648, 0x2653),
    (0x267f, 0x267f),
    (0x268a, 0x268f),
    (0x2693, 0x2693),
    (0x26a1, 0x26a1),
    (0x26aa, 0x26ab),
    (0x26bd, 0x26be),
    (0x26c4, 0x26c5),
    (0x26ce, 0x26ce),
    (0x26d4, 0x26d4),
    (0x26ea, 0x26ea),
    (0x26f2, 0x26f3),
    (0x26f5, 0x26f5),
    (0x26fa, 0x26fa),
    (0x26fd, 0x26fd),
    (0x2705, 0x2705),
    (0x270a, 0x270b),
    (0x2728, 0x2728),
    (0x274c, 0x274c),
    (0x274e, 0x274e),
    (0x2753, 0x2755),
    (0x2757, 0x2757),
    (0x2795, 0x2797),
    (0x27b0, 0x27b0),
    (0x27bf, 0x27bf),
    (0x2b1b, 0x2b1c),
    (0x2b50, 0x2b50),
    (0x2b55, 0x2b55),
    (0x2e80, 0x303e),
    (0x3041, 0x3247),
    (0x3250, 0xa4c6),
    (0xa960, 0xa97c),
    (0xac00, 0xd7a3),
    (0xf900, 0xfaff),
    (0xfe10, 0xfe19),
    (0xfe30, 0xfe6b),
    (0xff01, 0xff60),
    (0xffe0, 0xffe6),
    (0x1_6fe0, 0x1_b2fb),
    (0x1_d300, 0x1_d376),
    (0x1_f004, 0x1_f004),
    (0x1_f0cf, 0x1_f0cf),
    (0x1_f18e, 0x1_f18e),
    (0x1_f191, 0x1_f19a),
    (0x1_f200, 0x1_f320),
    (0x1_f32d, 0x1_f335),
    (0x1_f337, 0x1_f37c),
    (0x1_f37e, 0x1_f393),
    (0x1_f3a0, 0x1_f3ca),
    (0x1_f3cf, 0x1_f3d3),
    (0x1_f3e0, 0x1_f3f0),
    (0x1_f3f4, 0x1_f3f4),
    (0x1_f3f8, 0x1_f43e),
    (0x1_f440, 0x1_f440),
    (0x1_f442, 0x1_f4fc),
    (0x1_f4ff, 0x1_f53d),
    (0x1_f54b, 0x1_f54e),
    (0x1_f550, 0x1_f567),
    (0x1_f57a, 0x1_f57a),
    (0x1_f595, 0x1_f596),
    (0x1_f5a4, 0x1_f5a4),
    (0x1_f5fb, 0x1_f64f),
    (0x1_f680, 0x1_f6c5),
    (0x1_f6cc, 0x1_f6cc),
    (0x1_f6d0, 0x1_f6d2),
    (0x1_f6d5, 0x1_f6df),
    (0x1_f6eb, 0x1_f6ec),
    (0x1_f6f4, 0x1_f6fc),
    (0x1_f7e0, 0x1_f7f0),
    (0x1_f90c, 0x1_f93a),
    (0x1_f93c, 0x1_f945),
    (0x1_f947, 0x1_f9ff),
    (0x1_fa70, 0x1_faf8),
    (0x2_0000, 0x3_fffd),
];

fn display_width(character: char) -> usize {
    if is_combining(character) {
        0
    } else if in_ranges(&WIDE_RANGES, character) {
        2
    } else {
        1
    }
}

fn offsets(line: &str, columns: &[usize], width: fn(char) -> usize) -> Vec<usize> {
    let mut offsets = Vec::new();
    let mut column = 0;
    for (at, character) in line.char_indices() {
        let width = width(character);
        while (width > 0 || at == 0) && columns.get(offsets.len()).is_some_and(|c| *c <= column) {
            offsets.push(at);
        }
        column += width;
    }
    offsets.extend(columns[offsets.len()..].iter().map(|_| line.len()));
    offsets
}

fn aligned(line: &str, columns: &[usize], fits: impl Fn(&[usize]) -> bool) -> Vec<usize> {
    let shown = offsets(line, columns, display_width);
    if fits(&shown) {
        return shown;
    }
    let counted = offsets(line, columns, |_| 1);
    if fits(&counted) {
        counted
    } else {
        shown
    }
}

#[cfg(test)]
thread_local! {
    static GRID_STEPS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
fn count_steps(steps: usize) {
    GRID_STEPS.with(|total| total.set(total.get() + steps));
}

fn fresh(columns: usize) -> Vec<Cell> {
    let mut cells = Vec::new();
    for _ in 0..columns {
        cells.push(Vec::new());
    }
    cells
}

pub(super) fn is_simple_border(line: &str) -> bool {
    let trimmed = line.trim_end();
    trimmed.starts_with('=')
        && trimmed.contains(' ')
        && trimmed.bytes().all(|byte| byte == b'=' || byte == b' ')
}

pub(super) fn is_grid_border(line: &str) -> bool {
    line.len() >= 3
        && line.starts_with('+')
        && line.ends_with('+')
        && line
            .bytes()
            .all(|byte| matches!(byte, b'+' | b'-' | b'=' | b':'))
}

pub(super) fn is_simple_rule(line: &str) -> bool {
    line.starts_with('=') && line.bytes().all(|byte| matches!(byte, b'=' | b' '))
}

fn tidy(lines: impl Iterator<Item = String>) -> Cell {
    let mut cell: Cell = lines.map(|line| line.trim_end().to_owned()).collect();
    while cell.last().is_some_and(String::is_empty) {
        cell.pop();
    }
    let blank = cell.iter().take_while(|line| line.is_empty()).count();
    cell.drain(..blank);
    let indent_of = |line: &String| line.len() - line.trim_start_matches(' ').len();
    let filled = cell.iter().filter(|line| !line.is_empty());
    let indent = filled.map(indent_of).min().unwrap_or(0);
    for line in &mut cell {
        line.drain(..indent.min(line.len()));
    }
    cell
}

const STEPS_PER_CHARACTER: usize = 64;

fn display_columns(line: &str) -> Vec<usize> {
    let mut starts: Vec<usize> = Vec::new();
    let mut pending = None;
    for (at, character) in line.char_indices() {
        let width = display_width(character);
        if width == 0 {
            let after_border = starts
                .last()
                .is_none_or(|start| matches!(&line[*start..at], "|" | "+"));
            if after_border && pending.is_none() {
                pending = Some(at);
            }
            continue;
        }
        starts.push(pending.take().unwrap_or(at));
        if width == 2 {
            starts.push(at + character.len_utf8());
        }
    }
    if starts.is_empty() {
        starts.extend(pending);
    }
    starts
}

fn counted_columns(line: &str) -> Vec<usize> {
    line.char_indices().map(|(at, _)| at).collect()
}

struct Row<'a> {
    line: &'a str,
    starts: Vec<usize>,
}

impl Row<'_> {
    fn text(&self, left: usize, right: usize) -> &str {
        let offset = |column: usize| self.starts.get(column).copied().unwrap_or(self.line.len());
        &self.line[offset(left)..offset(right)]
    }
}

fn rows<'a>(lines: &[&'a str], columns: fn(&str) -> Vec<usize>) -> Vec<Row<'a>> {
    let row = |line: &&'a str| Row {
        line,
        starts: columns(line),
    };
    lines.iter().map(row).collect()
}

struct Grid<'a> {
    rows: Vec<Row<'a>>,
    steps: usize,
}

impl Grid<'_> {
    fn at(&self, row: usize, column: usize) -> char {
        self.rows
            .get(row)
            .and_then(|line| {
                let mut chars = line.text(column, column + 1).chars();
                let first = chars.next()?;
                chars.next().is_none().then_some(first)
            })
            .unwrap_or(' ')
    }

    fn along(&mut self, row: usize, left: usize, right: usize) -> bool {
        self.steps = self.steps.saturating_sub(right - left);
        (left..=right).all(|column| matches!(self.at(row, column), '-' | '=' | '+'))
    }

    fn down(&mut self, column: usize, top: usize, bottom: usize) -> bool {
        self.steps = self.steps.saturating_sub(bottom - top);
        (top..=bottom).all(|row| matches!(self.at(row, column), '|' | '+'))
    }

    fn cell(&mut self, top: usize, left: usize) -> Option<(usize, usize)> {
        let mut right = left + 1;
        while matches!(self.at(top, right), '-' | '=' | '+') && self.steps > 0 {
            self.steps -= 1;
            if self.at(top, right) == '+' {
                let mut bottom = top + 1;
                while matches!(self.at(bottom, right), '|' | '+') && self.steps > 0 {
                    self.steps -= 1;
                    if self.at(bottom, right) == '+'
                        && self.at(bottom, left) == '+'
                        && self.along(bottom, left, right)
                        && self.down(left, top, bottom)
                    {
                        return Some((bottom, right));
                    }
                    bottom += 1;
                }
            }
            right += 1;
        }
        None
    }

    fn text(&self, (top, left): (usize, usize), (bottom, right): (usize, usize)) -> Cell {
        tidy((top + 1..bottom).map(|row| {
            let line = &self.rows[row];
            line.text(left + 1, right.max(left + 1)).to_owned()
        }))
    }
}

fn traced(rows: Vec<Row>) -> Option<Table> {
    let height = rows.len().checked_sub(1)?;
    let width = rows[0].starts.len().checked_sub(1)?;
    if rows.iter().any(|line| line.starts.len() > width + 1) {
        return None;
    }
    let characters: usize = rows.iter().map(|line| line.starts.len()).sum();
    let mut done: Vec<usize> = rows[0].starts.iter().skip(1).map(|_| 0).collect();
    let mut grid = Grid {
        rows,
        steps: characters * STEPS_PER_CHARACTER,
    };
    let mut corners = BTreeSet::from([(0, 0)]);
    let mut cells = Vec::new();
    let mut covered = 0;
    while let Some((top, left)) = corners.pop_first() {
        if top == height || left == width || top < done[left] {
            continue;
        }
        let Some((bottom, right)) = grid.cell(top, left).filter(|(_, right)| *right <= width)
        else {
            continue;
        };
        done[left..right].fill(bottom);
        covered += (bottom - top) * (right - left);
        cells.push(((top, left), (bottom, right)));
        corners.extend([(top, right), (bottom, left)]);
    }
    if covered != height * width {
        return None;
    }
    let tops: BTreeSet<usize> = cells.iter().map(|((top, _), _)| *top).collect();
    let lefts: BTreeSet<usize> = cells.iter().map(|((_, left), _)| *left).collect();
    let tops: Vec<usize> = tops.into_iter().collect();
    let lefts: Vec<usize> = lefts.into_iter().collect();
    let mut table = Table {
        simplified: cells.len() != tops.len() * lefts.len(),
        rows: tops.iter().map(|_| fresh(lefts.len())).collect(),
    };
    for (start, end) in cells {
        let row = tops.partition_point(|top| *top < start.0);
        let column = lefts.partition_point(|left| *left < start.1);
        table.rows[row][column] = grid.text(start, end);
    }
    table
        .rows
        .retain(|row| row.iter().any(|cell| !cell.is_empty()));
    Some(table)
}

pub(super) fn most_cells(lines: &[&str]) -> usize {
    let border = lines.first().copied().unwrap_or_default();
    let columns = border.split(' ').filter(|part| !part.is_empty()).count();
    columns
        .max(border.matches('+').count())
        .saturating_mul(lines.len())
}

pub(super) fn grid(lines: &[&str]) -> Option<Table> {
    traced(rows(lines, display_columns))
        .or_else(|| traced(rows(lines, counted_columns)))
        .or_else(|| ragged_grid(lines))
}

fn ragged_grid(lines: &[&str]) -> Option<Table> {
    let top: Vec<char> = lines.first()?.chars().collect();
    let positions: Vec<usize> = top
        .iter()
        .enumerate()
        .filter(|(_, character)| **character == '+')
        .map(|(at, _)| at)
        .collect();
    if positions.len() < 2 {
        return None;
    }
    let columns = positions.len() - 1;
    let mut simplified = false;
    let mut rows = Vec::new();
    let mut cells: BTreeMap<usize, (usize, Cell)> = BTreeMap::new();
    let flush = |cells: &mut BTreeMap<usize, (usize, Cell)>, rows: &mut Vec<Vec<Cell>>| {
        if !cells.is_empty() {
            #[cfg(test)]
            count_steps(columns);
            let row = (0..columns).map(|column| {
                let (_, cell) = cells.remove(&column).unwrap_or_default();
                tidy(cell.into_iter())
            });
            rows.push(row.collect());
        }
    };
    for (at, line) in lines.iter().enumerate().skip(1) {
        if is_grid_border(line) {
            let characters: Vec<char> = line.chars().collect();
            simplified |= positions
                .iter()
                .any(|at| characters.get(*at).is_none_or(|c| *c != '+'));
            flush(&mut cells, &mut rows);
            continue;
        }
        let line = line.trim_end();
        let offsets = aligned(line, &positions, |at| {
            matches!(&line[at[columns]..], "|" | "+")
        });
        let last = offsets.partition_point(|at| *at < line.len()).min(columns);
        simplified |= last < columns;
        #[cfg(test)]
        count_steps(last);
        let boundary = |index: usize| line[offsets[index]..].starts_with(['|', '+']);
        let mut add = |column: usize, text: &str| {
            if text.trim().is_empty() {
                return;
            }
            let (read_to, cell) = cells.entry(column).or_insert((at, Vec::new()));
            if at > *read_to {
                cell.push(String::new());
            }
            cell.push(text.to_owned());
            *read_to = at + 1;
        };
        let mut column = 0;
        while column < last {
            let mut end = column + 1;
            while end < last && !boundary(end) {
                end += 1;
                simplified = true;
            }
            if boundary(end) {
                let mut inside = line[offsets[column]..offsets[end]].chars();
                inside.next();
                add(column, inside.as_str());
            } else {
                let mut inside = line[offsets[column]..].chars();
                inside.next();
                let text = inside.as_str();
                add(column, text.strip_suffix('|').unwrap_or(text));
            }
            column = end;
        }
        if boundary(columns) {
            let mut after = line[offsets[columns]..].chars();
            after.next();
            add(columns - 1, after.as_str());
        }
    }
    flush(&mut cells, &mut rows);
    Some(Table { rows, simplified })
}

fn rule_spans(line: &str) -> Vec<(usize, usize)> {
    let mut spans: Vec<(usize, usize)> = Vec::new();
    for (at, byte) in line.bytes().enumerate() {
        match spans.last_mut() {
            _ if byte == b' ' => {}
            Some((_, end)) if *end == at => *end += 1,
            _ => spans.push((at, at + 1)),
        }
    }
    spans
}

pub(super) fn simple(lines: &[&str]) -> Option<Table> {
    let columns = rule_spans(lines.first()?);
    if columns.len() < 2 {
        return None;
    }
    let edges: Vec<usize> = columns.iter().flat_map(|&(from, to)| [from, to]).collect();
    let rule = |line: &str| -> Option<Vec<usize>> {
        let dashes = line.starts_with('-') && line.bytes().all(|b| matches!(b, b'-' | b' '));
        if !dashes && !is_simple_rule(line) {
            return None;
        }
        let spans = rule_spans(line);
        spans
            .iter()
            .map(|(from, to)| {
                columns.binary_search_by_key(to, |column| column.1).ok()?;
                columns.binary_search_by_key(from, |column| column.0).ok()
            })
            .collect()
    };
    let spanned = lines
        .iter()
        .skip(1)
        .any(|line| rule(line).is_some_and(|starts| starts.len() < columns.len()));
    let every: Vec<usize> = columns.iter().enumerate().map(|(at, _)| at).collect();
    let mut table = Table {
        rows: Vec::new(),
        simplified: false,
    };
    let mut flush = |row: &mut Vec<(&str, Vec<usize>)>, starts: &[usize]| {
        let mut cells = fresh(columns.len());
        let mut read_to: Vec<usize> = columns.iter().map(|_| 0).collect();
        for (at, (line, offsets)) in row.iter().enumerate() {
            for (index, column) in starts.iter().enumerate() {
                let from = offsets[2 * column];
                if from >= line.len() {
                    break;
                }
                let next = starts.get(index + 1).map(|next| offsets[2 * next]);
                let to = next.unwrap_or(line.len()).min(line.len());
                let text = &line[from..to];
                if text.trim().is_empty() {
                    continue;
                }
                if at > read_to[*column] {
                    cells[*column].push(String::new());
                }
                cells[*column].push(text.to_owned());
                read_to[*column] = at + 1;
            }
        }
        for cell in &mut cells {
            *cell = tidy(cell.drain(..));
        }
        row.clear();
        if cells.iter().any(|cell| !cell.is_empty()) {
            table.simplified |= starts.len() < columns.len();
            table.rows.push(cells);
        }
    };
    let mut row: Vec<(&str, Vec<usize>)> = Vec::new();
    for line in &lines[1..] {
        if let Some(starts) = rule(line) {
            flush(&mut row, &starts);
            continue;
        }
        if is_simple_border(line) {
            flush(&mut row, &every);
            continue;
        }
        let offsets = aligned(line, &edges, |at| {
            spanned
                || at[1..]
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .all(|[end, start]| line[*end..*start].trim().is_empty())
        });
        if !line[..offsets[2]].trim().is_empty() {
            flush(&mut row, &every);
        }
        row.push((line, offsets));
    }
    flush(&mut row, &every);
    Some(table)
}

#[cfg(test)]
mod grid_tests;
