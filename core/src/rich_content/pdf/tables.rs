use super::*;
use crate::rich_content::bidi::{is_strong_ltr, is_strong_rtl};

pub(super) struct TableRuns {
    pub(super) tables: Vec<(SimpleTable, CanvasRect, std::ops::Range<usize>)>,
    pub(super) header: Vec<usize>,
}

const MAX_HEADER_ROWS: usize = 2;
const GAP_RATIO: i64 = 2;
const MAX_JOINED_WORDS: usize = 4;
const MAX_PLACED_WORDS: usize = 16;
const MIN_ROWS_BESIDE_CENTRED_TEXT: usize = 8;

#[cfg(test)]
thread_local! {
    pub(super) static PLACED_WORDS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
thread_local! {
    pub(super) static TABLE_RUN_STEPS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

struct Beside {
    lefts: Vec<i64>,
    least_right: Vec<i64>,
}

impl Beside {
    fn new(mut spans: Vec<(i64, i64)>) -> Self {
        spans.sort_unstable();
        let mut least = i64::MAX;
        let mut least_right: Vec<i64> = spans
            .iter()
            .rev()
            .map(|(_, right)| {
                least = least.min(*right);
                least
            })
            .collect();
        least_right.reverse();
        Beside {
            lefts: spans.into_iter().map(|(left, _)| left).collect(),
            least_right,
        }
    }

    fn any(&self, after: i64, within: i64) -> bool {
        let first = self.lefts.partition_point(|left| *left <= after);
        self.least_right
            .get(first)
            .is_some_and(|right| *right <= within)
    }
}

#[cfg(test)]
thread_local! {
    pub(super) static SPLIT_CELL_STEPS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

enum Fit {
    Same,
    Wider(Vec<i64>),
    Apart,
}

fn assign(xs: &[i64], anchors: &[i64], tolerance: i64) -> Option<Vec<usize>> {
    let mut columns = Vec::new();
    let mut next = 0;
    for x in xs {
        #[cfg(test)]
        TABLE_RUN_STEPS.set(TABLE_RUN_STEPS.get() + 1);
        let from = anchors.partition_point(|anchor| *anchor < x.saturating_sub(tolerance));
        let column = from.max(next);
        if anchors
            .get(column)
            .is_none_or(|anchor| *anchor > x.saturating_add(tolerance))
        {
            return None;
        }
        columns.push(column);
        next = column + 1;
    }
    Some(columns)
}

fn fit(row: &[&TextItem], anchors: &[i64], tolerance: i64) -> Fit {
    let xs: Vec<i64> = row.iter().map(|item| item.x_emu).collect();
    if assign(&xs, anchors, tolerance).is_some() {
        Fit::Same
    } else if xs.len() > anchors.len() && assign(anchors, &xs, tolerance).is_some() {
        Fit::Wider(xs)
    } else {
        Fit::Apart
    }
}

fn row_chains(rows: &[Vec<&TextItem>]) -> Vec<(usize, usize)> {
    let mut chains = Vec::new();
    let mut begin = 0;
    while begin < rows.len() {
        if rows[begin].len() < 2 {
            begin += 1;
            continue;
        }
        let end = begin
            + rows[begin..]
                .iter()
                .take_while(|row| row.len() >= 2)
                .count();
        let gaps: Vec<i64> = rows[begin..end]
            .windows(2)
            .map(|pair| pair[1][0].y_emu - pair[0][0].y_emu)
            .collect();
        let mut from = begin;
        for (index, gap) in gaps.iter().enumerate() {
            let neighbours = [index.checked_sub(1), Some(index + 1)]
                .into_iter()
                .flatten()
                .filter_map(|at| gaps.get(at));
            if neighbours
                .min()
                .is_some_and(|near| *gap >= near * GAP_RATIO)
            {
                chains.push((from, begin + index + 1));
                from = begin + index + 1;
            }
        }
        chains.push((from, end));
        begin = end;
    }
    chains
}

fn anchored_runs(rows: &[Vec<&TextItem>]) -> Vec<(usize, usize, Vec<i64>)> {
    let mut runs = Vec::new();
    for (from, to) in row_chains(rows) {
        let mut begin = from;
        while begin < to {
            let tolerance = rows[begin][0].height_emu.max(1);
            let mut anchors: Vec<i64> = rows[begin].iter().map(|item| item.x_emu).collect();
            let mut end = begin + 1;
            while end < to {
                match fit(&rows[end], &anchors, tolerance) {
                    Fit::Same => {}
                    Fit::Wider(wider) => anchors = wider,
                    Fit::Apart => break,
                }
                end += 1;
            }
            runs.push((begin, end, anchors));
            begin = end;
        }
    }
    runs
}

fn spaced(row: &[&TextItem]) -> bool {
    row.windows(2)
        .all(|pair| pair[0].x_emu + pair[0].width_emu < pair[1].x_emu - pair[0].height_emu)
}

pub(super) fn same_row(first: &TextItem, item: &TextItem) -> bool {
    (first.y_emu - item.y_emu).abs() <= item.height_emu / 2
}

fn real_words(item: &TextItem) -> Option<Vec<(usize, usize, i64, i64)>> {
    let covered: usize = item.extents.iter().map(|extent| extent.bytes).sum();
    if item.extents.is_empty() || covered != item.text.len() {
        return None;
    }
    words_of(&item.text, &item.extents)
}

fn estimated_words(item: &TextItem) -> Vec<(usize, usize, i64, i64)> {
    let units = item.text.chars().count() as i64;
    let mut offset = 0;
    let (mut counted_to, mut counted) = (0, 0);
    item.text
        .split(char::is_whitespace)
        .map(|word| {
            let start = offset;
            offset += word.len() + 1;
            (start, word)
        })
        .filter(|(_, word)| !word.is_empty())
        .map(|(start, word)| {
            #[cfg(test)]
            super::layout::page_work(start - counted_to);
            counted += item.text[counted_to..start].chars().count() as i64;
            counted_to = start;
            let before = counted;
            let length = word.chars().count() as i64;
            let x = item.x_emu + item.width_emu * before / units;
            (
                start,
                start + word.len(),
                x,
                x + item.width_emu * length / units,
            )
        })
        .collect()
}

fn crowded_piece(extents: &[Extent], words: &[(usize, usize, i64, i64)]) -> bool {
    let mut piece = 0;
    let mut end = extents[0].bytes;
    let mut count = 0;
    for (start, ..) in words {
        while *start >= end {
            piece += 1;
            end += extents[piece].bytes;
            count = 0;
        }
        count += 1;
        if count > MAX_JOINED_WORDS {
            return true;
        }
    }
    false
}

fn item_words(item: &TextItem) -> Option<Vec<TextItem>> {
    let real = real_words(item);
    let words = real.clone().unwrap_or_else(|| estimated_words(item));
    if words.len() <= 1 {
        return Some(vec![item.clone()]);
    }
    let limit = match real {
        Some(_) if !crowded_piece(&item.extents, &words) => MAX_PLACED_WORDS,
        _ => MAX_JOINED_WORDS,
    };
    if words.len() > limit || item.faces.len() > 1 || !item.links.is_empty() {
        return None;
    }
    Some(
        words
            .into_iter()
            .map(|(start, end, left, right)| {
                #[cfg(test)]
                PLACED_WORDS.set(PLACED_WORDS.get() + 1);
                TextItem {
                    text: item.text[start..end].to_owned(),
                    x_emu: left,
                    width_emu: (right - left).max(1),
                    faces: item
                        .faces
                        .first()
                        .map(|span| FaceSpan {
                            bytes: end - start,
                            face: span.face.clone(),
                        })
                        .into_iter()
                        .collect(),
                    extents: Vec::new(),
                    ..item.clone()
                }
            })
            .collect(),
    )
}

fn row_words(text: &[TextItem], row: &[usize]) -> Option<Vec<TextItem>> {
    let mut words = Vec::new();
    for index in row {
        #[cfg(test)]
        SPLIT_CELL_STEPS.set(SPLIT_CELL_STEPS.get() + 1);
        words.extend(item_words(&text[*index])?);
    }
    words.sort_by_key(|word| word.x_emu);
    Some(words)
}

fn spliced(
    text: &[TextItem],
    mut split: std::collections::BTreeMap<usize, Vec<TextItem>>,
) -> Option<(Vec<TextItem>, Vec<bool>)> {
    (!split.is_empty()).then(|| {
        let mut joined = Vec::new();
        let mut items = Vec::new();
        for (index, item) in text.iter().enumerate() {
            let cells = split.remove(&index);
            let was_split = cells.is_some();
            for cell in cells.unwrap_or_else(|| vec![item.clone()]) {
                items.push(cell);
                joined.push(was_split);
            }
        }
        (items, joined)
    })
}

pub(super) fn split_joined_cells(text: &[TextItem]) -> Option<(Vec<TextItem>, Vec<bool>)> {
    let mut rows: Vec<Vec<usize>> = Vec::new();
    for (index, item) in text.iter().enumerate() {
        match rows.last_mut() {
            Some(row) if same_row(&text[row[0]], item) => row.push(index),
            _ => rows.push(vec![index]),
        }
    }
    let mut split: std::collections::BTreeMap<usize, Vec<TextItem>> =
        std::collections::BTreeMap::new();
    let memo: Vec<std::cell::OnceCell<Option<Vec<TextItem>>>> =
        rows.iter().map(|_| std::cell::OnceCell::new()).collect();
    let words_of_row = |at: usize| memo[at].get_or_init(|| row_words(text, &rows[at])).as_ref();
    let mut at = 0;
    while at < rows.len() {
        let header = (rows[at].len() >= 2)
            .then(|| words_of_row(at))
            .flatten()
            .filter(|words| words.len() >= 2);
        let Some(header) = header else {
            at += 1;
            continue;
        };
        let tolerance = header[0].height_emu.max(1);
        let candidates = || {
            (at + 1..rows.len())
                .map_while(|row| words_of_row(row).filter(|words| words.len() == header.len()))
        };
        let edges: Vec<i64> = candidates()
            .next()
            .map(|words| {
                words
                    .iter()
                    .map(|word| word.x_emu + word.width_emu)
                    .collect()
            })
            .unwrap_or_default();
        let left_aligned =
            |word: &TextItem, column: usize| (word.x_emu - header[column].x_emu).abs() <= tolerance;
        let right_aligned = |word: &TextItem, column: usize| {
            let right = word.x_emu + word.width_emu;
            word.x_emu >= header[column].x_emu - tolerance
                && header
                    .get(column + 1)
                    .is_none_or(|next| right <= next.x_emu)
                && (right - edges[column]).abs() <= tolerance
        };
        let below = candidates()
            .take_while(|words| {
                words
                    .iter()
                    .enumerate()
                    .all(|(column, word)| left_aligned(word, column) || right_aligned(word, column))
            })
            .count();
        if below < 2 {
            at += 1;
            continue;
        }
        for (row, words) in rows[at + 1..=at + below].iter().zip(candidates()) {
            let mut column = 0;
            for index in row {
                let mut cells = item_words(&text[*index]).unwrap_or_default();
                for cell in &mut cells {
                    if !left_aligned(&words[column], column) {
                        cell.x_emu = header[column].x_emu;
                    }
                    column += 1;
                }
                split.insert(*index, cells);
            }
        }
        for index in &rows[at] {
            split.extend(item_words(&text[*index]).map(|words| (*index, words)));
        }
        at += below + 1;
    }
    spliced(text, split)
}

pub(super) fn split_adjoining_rows(
    text: &[TextItem],
    runs: &TableRuns,
) -> Option<(Vec<TextItem>, Vec<bool>)> {
    let mut split = std::collections::BTreeMap::new();
    for (_, _, range) in &runs.tables {
        let rows = &text[range.clone()];
        let first = &rows[0];
        let anchors: Vec<i64> = rows
            .iter()
            .take_while(|item| same_row(first, item))
            .map(|item| item.x_emu)
            .collect();
        let (Some(second), Some(last)) = (rows.get(anchors.len()), rows.last()) else {
            continue;
        };
        let pitch = second.y_emu - first.y_emu;
        let tolerance = first.height_emu;
        for (at, edge) in [(range.start.checked_sub(1), first), (Some(range.end), last)] {
            let Some(at) = at else {
                continue;
            };
            let Some(item) = text.get(at) else {
                continue;
            };
            let alone = [at.checked_sub(1), Some(at + 1)]
                .into_iter()
                .flatten()
                .filter_map(|other| text.get(other))
                .all(|other| !same_row(item, other));
            if !alone || ((item.y_emu - edge.y_emu).abs() - pitch).abs() > tolerance / 2 {
                continue;
            }
            let Some(cells) = item_words(item) else {
                continue;
            };
            let xs: Vec<i64> = cells.iter().map(|cell| cell.x_emu).collect();
            if xs.len() == anchors.len() && assign(&xs, &anchors, tolerance).is_some() {
                split.insert(at, cells);
            }
        }
    }
    spliced(text, split)
}

fn list_lines(
    text: &[TextItem],
    tables: &[(usize, usize, Vec<i64>)],
    ranges: &[std::ops::Range<usize>],
    outside: &[usize],
) -> Vec<usize> {
    let second_column = tables.iter().map(|(.., anchors)| anchors[1]).min();
    let bottom = |item: &TextItem| item.y_emu.saturating_add(item.height_emu);
    let mut table_bottom = i64::MIN;
    let mut pending = ranges.iter().peekable();
    let mut before: Option<(usize, bool)> = None;
    let mut lines = Vec::new();
    for &index in outside {
        let item = &text[index];
        while let Some(above) = pending.next_if(|range| range.end <= index) {
            table_bottom = text[above.clone()]
                .iter()
                .map(bottom)
                .fold(table_bottom, i64::max);
        }
        let mut characters = item.text.chars();
        let marked = characters
            .next()
            .is_some_and(|glyph| BULLETS.contains(&glyph))
            && characters.next() == Some(' ');
        let above = before
            .filter(|(at, _)| at + 1 == index)
            .map(|(at, listed)| (&text[at], listed));
        let wrapped = above.is_some_and(|(line, listed)| {
            listed && item.x_emu >= line.x_emu && item.y_emu - line.y_emu <= 2 * line.height_emu
        });
        let listed = marked || wrapped;
        before = Some((index, listed));
        let under_the_line_above = above.is_none_or(|(line, _)| {
            item.x_emu < line.x_emu + line.width_emu && line.x_emu < item.x_emu + item.width_emu
        });
        if listed
            && under_the_line_above
            && second_column.is_some_and(|column| item.x_emu + item.height_emu < column)
            && table_bottom <= item.y_emu
            && pending
                .peek()
                .is_none_or(|below| bottom(item) <= text[below.start].y_emu)
        {
            lines.push(index);
        }
    }
    lines
}

pub(super) fn detect_table_runs(
    text: &[TextItem],
    positioned: bool,
    joined: &[bool],
) -> Option<TableRuns> {
    if text.len() < 4 {
        return None;
    }
    let mut rows: Vec<Vec<&TextItem>> = Vec::new();
    for item in text {
        if let Some(row) = rows
            .last_mut()
            .filter(|row| (row[0].y_emu - item.y_emu).abs() <= item.height_emu / 2)
        {
            row.push(item);
        } else {
            rows.push(vec![item]);
        }
    }
    let mut starts = vec![0];
    for row in &mut rows {
        row.sort_by_key(|item| item.x_emu);
        starts.push(starts[starts.len() - 1] + row.len());
    }
    let runs = anchored_runs(&rows);
    let row_spaced = |at: usize| {
        spaced(&rows[at])
            || joined.len() == text.len() && joined[starts[at]..starts[at + 1]].iter().all(|j| *j)
    };
    let is_table = |begin: usize, end: usize| {
        let count = end - begin;
        count >= 2 && (count >= 3 || count == rows.len())
    };
    let (tables, loose): (Vec<_>, Vec<_>) = runs
        .into_iter()
        .partition(|(begin, end, _)| is_table(*begin, *end) && (*begin..*end).all(row_spaced));
    let first_table = tables.first()?.0;
    let loose_rows: usize = loose.iter().map(|(begin, end, _)| end - begin).sum();
    if loose
        .iter()
        .any(|(begin, end, _)| *end > first_table || !(*begin..*end).all(row_spaced))
        || loose_rows > MAX_HEADER_ROWS
    {
        return None;
    }
    let header: Vec<usize> = loose
        .iter()
        .flat_map(|(begin, end, _)| starts[*begin]..starts[*end])
        .collect();
    let table_ranges: Vec<std::ops::Range<usize>> = tables
        .iter()
        .map(|(begin, end, _)| starts[*begin]..starts[*end])
        .collect();
    let mut pending = table_ranges.iter().peekable();
    let outside: Vec<usize> = text
        .iter()
        .enumerate()
        .map(|(index, _)| index)
        .filter(|index| {
            while pending.next_if(|range| range.end <= *index).is_some() {}
            !pending.peek().is_some_and(|range| range.contains(index))
        })
        .collect();
    let span = |index: &usize| {
        (
            text[*index].x_emu,
            text[*index].x_emu + text[*index].width_emu,
        )
    };
    let listed = if positioned {
        Vec::new()
    } else {
        list_lines(text, &tables, &table_ranges, &outside)
    };
    let outside_beside = Beside::new(
        outside
            .iter()
            .filter(|index| listed.binary_search(index).is_err())
            .map(span)
            .collect(),
    );
    let header_beside = Beside::new(
        outside
            .iter()
            .filter(|index| header.binary_search(index).is_ok())
            .map(span)
            .collect(),
    );
    let tallest = outside
        .iter()
        .map(|index| text[*index].height_emu)
        .max()
        .unwrap_or(0);
    let mut by_top = outside;
    by_top.sort_by_key(|index| (text[*index].y_emu, *index));
    let mut found = Vec::new();
    for ((begin, end, anchors), range) in tables.into_iter().zip(table_ranges.iter()) {
        let tolerance = rows[begin][0].height_emu.max(1);
        let items = || rows[begin..end].iter().flatten();
        let min_x = items().map(|item| item.x_emu).min()?;
        let min_y = items().map(|item| item.y_emu).min()?;
        let max_x = items().map(|item| item.x_emu + item.width_emu).max()?;
        let max_y = items().map(|item| item.y_emu + item.height_emu).max()?;
        let relaxed = !joined.is_empty() && end - begin >= MIN_ROWS_BESIDE_CENTRED_TEXT;
        let after = min_x + tolerance;
        let besides = if relaxed {
            &header_beside
        } else {
            &outside_beside
        };
        if besides.any(after, max_x) {
            return None;
        }
        if relaxed {
            let reach = min_y.saturating_sub(tallest);
            let first = by_top.partition_point(|index| text[*index].y_emu <= reach);
            if by_top[first..]
                .iter()
                .take_while(|index| text[**index].y_emu < max_y)
                .any(|index| {
                    #[cfg(test)]
                    TABLE_RUN_STEPS.set(TABLE_RUN_STEPS.get() + 1);
                    let item = &text[*index];
                    item.x_emu > after
                        && item.x_emu + item.width_emu <= max_x
                        && item.y_emu + item.height_emu > min_y
                })
            {
                return None;
            }
        }
        let mut grid: Vec<Vec<Paragraph>> = rows[begin..end]
            .iter()
            .map(|row| {
                let columns = assign(
                    &row.iter().map(|item| item.x_emu).collect::<Vec<_>>(),
                    &anchors,
                    tolerance,
                )?;
                let mut cells: Vec<Option<Paragraph>> = anchors.iter().map(|_| None).collect();
                for (item, column) in row.iter().zip(columns) {
                    cells[column] = Some(if positioned {
                        styled_paragraph((*item).clone(), false, false)
                    } else {
                        linked_paragraph((*item).clone(), false, false)
                    });
                }
                Some(
                    cells
                        .into_iter()
                        .map(|cell| {
                            cell.unwrap_or_else(|| pdf_paragraph(String::new(), false, false))
                        })
                        .collect(),
                )
            })
            .collect::<Option<_>>()?;
        let mut lettered = grid
            .iter()
            .flatten()
            .filter(|paragraph| holds_letter(paragraph));
        let right_to_left = lettered.clone().next().is_some()
            && lettered.all(|paragraph| paragraph.style.direction == TextDirection::RightToLeft);
        let direction = if right_to_left {
            for row in &mut grid {
                row.reverse();
            }
            TextDirection::RightToLeft
        } else {
            TextDirection::LeftToRight
        };
        found.push((
            SimpleTable {
                rows: grid
                    .into_iter()
                    .map(|row| TableRow {
                        cells: row
                            .into_iter()
                            .map(|paragraph| TableCell {
                                paragraphs: vec![paragraph],
                            })
                            .collect(),
                    })
                    .collect(),
                direction,
                ..SimpleTable::default()
            },
            CanvasRect {
                x_emu: min_x,
                y_emu: min_y,
                width_emu: max_x - min_x,
                height_emu: max_y - min_y,
            },
            range.clone(),
        ));
    }
    Some(TableRuns {
        tables: found,
        header,
    })
}

pub(super) fn holds_letter(paragraph: &Paragraph) -> bool {
    paragraph
        .runs
        .iter()
        .flat_map(|run| run.text.chars())
        .any(|character| is_strong_ltr(character) || is_strong_rtl(character))
}

pub(super) fn side_by_side_refusal() -> SafetyError {
    unsupported(
        "text sits side by side (columns, a table that is not a rectangular grid, or parts of one line placed separately), so the page has no single-column reading order in PDF-1",
    )
}

pub(super) fn side_by_side(text: &[TextItem]) -> bool {
    rows_share_a_line(text) || staircase(text)
}

const STAIRCASE_GAP_EM: i64 = 2;
const STAIRCASE_JUMPS: usize = 5;

fn staircase(text: &[TextItem]) -> bool {
    let mut lines: Vec<&TextItem> = text
        .iter()
        .filter(|item| !item.text.trim().is_empty())
        .collect();
    lines.sort_by_key(|item| (item.y_emu, item.x_emu));
    let apart = |a: &TextItem, b: &TextItem| {
        let gap = a.x_emu.max(b.x_emu).saturating_sub(
            a.x_emu
                .saturating_add(a.width_emu)
                .min(b.x_emu.saturating_add(b.width_emu)),
        );
        gap > a
            .height_emu
            .max(b.height_emu)
            .saturating_mul(STAIRCASE_GAP_EM)
    };
    let mut jumps = 0;
    for pair in lines.windows(2) {
        jumps = if apart(pair[0], pair[1]) {
            jumps + 1
        } else {
            0
        };
        if jumps >= STAIRCASE_JUMPS {
            return true;
        }
    }
    false
}

fn rows_share_a_line(text: &[TextItem]) -> bool {
    let (mut left, mut right, mut bottom, mut height) = (0, 0, i64::MIN, 0);
    for item in text.iter().filter(|item| !item.text.trim().is_empty()) {
        let item_bottom = item.y_emu.saturating_add(item.height_emu);
        if item.y_emu < bottom.saturating_sub(item.height_emu / 8) {
            left = left.min(item.x_emu);
            right = right.max(item.x_emu);
            bottom = bottom.max(item_bottom);
            height = height.max(item.height_emu);
        } else {
            (left, right, bottom, height) = (item.x_emu, item.x_emu, item_bottom, item.height_emu);
        }
        if right.saturating_sub(left) > height {
            return true;
        }
    }
    false
}
