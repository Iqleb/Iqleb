use super::content::{Rule, RuleAxis};
use super::links::words_of;
use super::tables::{holds_letter, same_row, TableRuns};
use super::*;

const POINT: i64 = 12_700;
pub(super) const LINE_GAP: i64 = 2 * POINT;
const EXTENT_SLACK: i64 = 4 * POINT;
const MAX_GRIDS: usize = 16;
const MAX_CELLS: usize = 16_384;
const MIN_FILLED_CELLS: usize = 4;

#[cfg(test)]
thread_local! {
    pub(super) static RULED_STEPS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn step() {
    #[cfg(test)]
    RULED_STEPS.set(RULED_STEPS.get() + 1);
}

#[derive(Clone, Copy)]
pub(super) struct RuleLine {
    pub(super) at: i64,
    pub(super) from: i64,
    pub(super) to: i64,
}

struct Grid {
    xs: Vec<i64>,
    ys: Vec<i64>,
}

pub(super) fn merged(rules: &[Rule], axis: RuleAxis) -> Vec<RuleLine> {
    let mut lines: Vec<RuleLine> = rules
        .iter()
        .filter(|rule| rule.axis == axis)
        .map(|rule| {
            step();
            match axis {
                RuleAxis::Horizontal => RuleLine {
                    at: rule.y_emu,
                    from: rule.x_emu,
                    to: rule.x_emu.saturating_add(rule.length_emu),
                },
                RuleAxis::Vertical => RuleLine {
                    at: rule.x_emu,
                    from: rule.y_emu,
                    to: rule.y_emu.saturating_add(rule.length_emu),
                },
            }
        })
        .collect();
    lines.sort_unstable_by_key(|line| (line.at, line.from));
    let mut out = Vec::new();
    let mut begin = 0;
    while begin < lines.len() {
        let anchor = lines[begin].at;
        let end = begin
            + lines[begin..]
                .iter()
                .take_while(|line| line.at - anchor <= LINE_GAP)
                .count();
        let cluster = &mut lines[begin..end];
        cluster.sort_unstable_by_key(|line| line.from);
        let mut current = RuleLine {
            at: anchor,
            ..cluster[0]
        };
        for line in &cluster[1..] {
            step();
            if line.from <= current.to.saturating_add(LINE_GAP) {
                current.to = current.to.max(line.to);
            } else {
                out.push(current);
                current = RuleLine {
                    at: anchor,
                    ..*line
                };
            }
        }
        out.push(current);
        begin = end;
    }
    out
}

fn distinct(mut values: Vec<i64>) -> Vec<i64> {
    values.sort_unstable();
    let mut out: Vec<i64> = Vec::new();
    for value in values {
        if out.last().is_none_or(|last| value - last > LINE_GAP) {
            out.push(value);
        }
    }
    out
}

fn vertical_groups(verticals: &[RuleLine]) -> Vec<(i64, i64, Vec<i64>)> {
    let mut order: Vec<&RuleLine> = verticals.iter().collect();
    order.sort_unstable_by_key(|line| (line.from, line.to));
    let mut groups = Vec::new();
    let mut begin = 0;
    while begin < order.len() {
        let anchor = order[begin].from;
        let end = begin
            + order[begin..]
                .iter()
                .take_while(|line| line.from - anchor <= LINE_GAP)
                .count();
        let cluster = &mut order[begin..end];
        cluster.sort_unstable_by_key(|line| line.to);
        let mut inner = 0;
        while inner < cluster.len() {
            step();
            let bottom = cluster[inner].to;
            let stop = inner
                + cluster[inner..]
                    .iter()
                    .take_while(|line| line.to - bottom <= LINE_GAP)
                    .count();
            let xs = distinct(cluster[inner..stop].iter().map(|line| line.at).collect());
            if xs.len() >= 3 {
                groups.push((anchor, bottom, xs));
            }
            inner = stop;
        }
        begin = end;
    }
    groups.sort_unstable_by_key(|(top, _, xs)| (*top, xs[0]));
    groups.truncate(MAX_GRIDS);
    groups
}

fn grid_of(top: i64, bottom: i64, xs: Vec<i64>, horizontals: &[RuleLine]) -> Option<Grid> {
    let (left, right) = (xs[0], xs[xs.len() - 1]);
    let first = horizontals.partition_point(|line| line.at < top - LINE_GAP);
    let mut ys = Vec::new();
    for line in horizontals[first..]
        .iter()
        .take_while(|line| line.at <= bottom + LINE_GAP)
    {
        step();
        if line.to < left - EXTENT_SLACK || line.from > right + EXTENT_SLACK {
            continue;
        }
        if line.from < left - EXTENT_SLACK
            || line.to > right + EXTENT_SLACK
            || line.from > left + EXTENT_SLACK
            || line.to < right - EXTENT_SLACK
        {
            return None;
        }
        ys.push(line.at);
    }
    let ys = distinct(ys);
    let (first, last) = (*ys.first()?, *ys.last()?);
    ((xs.len() - 1).saturating_mul(ys.len().saturating_sub(1)) <= MAX_CELLS
        && ys.len() >= 3
        && (first - top).abs() <= EXTENT_SLACK
        && (last - bottom).abs() <= EXTENT_SLACK)
        .then_some(Grid { xs, ys })
}

fn overlaps(a: &Grid, b: &Grid) -> bool {
    a.xs[0] < b.xs[b.xs.len() - 1]
        && b.xs[0] < a.xs[a.xs.len() - 1]
        && a.ys[0] < b.ys[b.ys.len() - 1]
        && b.ys[0] < a.ys[a.ys.len() - 1]
}

fn separate(grids: Vec<Grid>) -> Vec<Grid> {
    let alone: Vec<bool> = grids
        .iter()
        .enumerate()
        .map(|(at, grid)| {
            grids
                .iter()
                .enumerate()
                .all(|(other, rival)| at == other || !overlaps(grid, rival))
        })
        .collect();
    grids
        .into_iter()
        .zip(alone)
        .filter_map(|(grid, alone)| alone.then_some(grid))
        .collect()
}

fn locate(grid: &Grid, item: &TextItem) -> Option<(usize, usize)> {
    let cx = item.x_emu + item.width_emu / 2;
    let cy = item.y_emu + item.height_emu / 2;
    let (left, right) = (grid.xs[0], grid.xs[grid.xs.len() - 1]);
    let (top, bottom) = (grid.ys[0], grid.ys[grid.ys.len() - 1]);
    if cx < left || cx >= right || cy < top || cy >= bottom {
        return None;
    }
    Some((
        grid.xs.partition_point(|x| *x <= cx) - 1,
        grid.ys.partition_point(|y| *y <= cy) - 1,
    ))
}

fn crowds(grid: &Grid, item: &TextItem, rescue: bool) -> bool {
    let reach = if rescue {
        -(item.height_emu / 2)
    } else {
        item.height_emu
    };
    item.x_emu < grid.xs[grid.xs.len() - 1]
        && item.x_emu + item.width_emu > grid.xs[0]
        && item.y_emu + item.height_emu > grid.ys[0] - reach
        && item.y_emu < grid.ys[grid.ys.len() - 1] + reach
}

fn spills(grid: &Grid, item: &TextItem, column: usize) -> bool {
    item.x_emu < grid.xs[column] - EXTENT_SLACK
        || item.x_emu + item.width_emu > grid.xs[column + 1] + EXTENT_SLACK
}

fn cut_at_rules(grids: &[Grid], item: &TextItem) -> Option<Vec<TextItem>> {
    let grid = grids
        .iter()
        .find(|grid| locate(grid, item).is_some_and(|(column, _)| spills(grid, item, column)))?;
    let covered: usize = item.extents.iter().map(|extent| extent.bytes).sum();
    if covered != item.text.len() {
        return None;
    }
    let mut cells: Vec<(usize, usize, usize, i64, i64)> = Vec::new();
    for (start, end, left, right) in words_of(&item.text, &item.extents)? {
        let column = grid.xs.partition_point(|x| *x <= left);
        match cells.last_mut() {
            Some(cell) if cell.0 == column => (cell.2, cell.4) = (end, right),
            _ => cells.push((column, start, end, left, right)),
        }
    }
    Some(
        cells
            .into_iter()
            .map(|(_, start, end, left, right)| TextItem {
                text: item.text[start..end].to_owned(),
                x_emu: left,
                width_emu: right - left,
                faces: Vec::new(),
                extents: Vec::new(),
                ..item.clone()
            })
            .collect(),
    )
}

fn finish(rows: Vec<Vec<Vec<Paragraph>>>) -> SimpleTable {
    let mut lettered = rows
        .iter()
        .flatten()
        .flatten()
        .filter(|paragraph| holds_letter(paragraph));
    let right_to_left = lettered.clone().next().is_some()
        && lettered.all(|paragraph| paragraph.style.direction == TextDirection::RightToLeft);
    let mut rows = rows;
    if right_to_left {
        for row in &mut rows {
            row.reverse();
        }
    }
    SimpleTable {
        rows: rows
            .into_iter()
            .map(|row| TableRow {
                cells: row
                    .into_iter()
                    .map(|paragraphs| TableCell { paragraphs })
                    .collect(),
            })
            .collect(),
        direction: if right_to_left {
            TextDirection::RightToLeft
        } else {
            TextDirection::LeftToRight
        },
        ..SimpleTable::default()
    }
}

struct Ruled {
    table: SimpleTable,
    bounds: CanvasRect,
    members: Vec<usize>,
}

fn ruled_table(
    text: &[TextItem],
    grid: &Grid,
    inside: &[(usize, usize, usize)],
    positioned: bool,
) -> Option<Ruled> {
    let columns = grid.xs.len() - 1;
    let rows = grid.ys.len() - 1;
    let mut cells: Vec<Vec<usize>> = grid
        .ys
        .windows(2)
        .flat_map(|_| grid.xs.windows(2))
        .map(|_| Vec::new())
        .collect();
    for (index, column, row) in inside {
        step();
        let item = &text[*index];
        if spills(grid, item, *column) {
            return None;
        }
        cells[row * columns + column].push(*index);
    }
    let filled = cells.iter().filter(|cell| !cell.is_empty()).count();
    if filled < MIN_FILLED_CELLS
        || cells.iter().any(|cell| {
            cell.windows(2)
                .any(|pair| same_row(&text[pair[0]], &text[pair[1]]))
        })
    {
        return None;
    }
    let paragraph = |index: &usize| {
        let item = text[*index].clone();
        if positioned {
            styled_paragraph(item, false, false)
        } else {
            linked_paragraph(item, false, false)
        }
    };
    let grid_rows = cells
        .chunks(columns)
        .map(|row| {
            row.iter()
                .map(|cell| {
                    if cell.is_empty() {
                        vec![pdf_paragraph(String::new(), false, false)]
                    } else {
                        cell.iter().map(paragraph).collect()
                    }
                })
                .collect()
        })
        .collect();
    let (left, top) = (grid.xs[0], grid.ys[0]);
    Some(Ruled {
        table: finish(grid_rows),
        bounds: CanvasRect {
            x_emu: left,
            y_emu: top,
            width_emu: grid.xs[columns] - left,
            height_emu: grid.ys[rows] - top,
        },
        members: inside.iter().map(|(index, ..)| *index).collect(),
    })
}

pub(super) fn ruled_runs(
    text: &mut Vec<TextItem>,
    rules: &[Rule],
    positioned: bool,
    existing: Option<&TableRuns>,
    rescue: bool,
) -> Option<TableRuns> {
    let verticals = merged(rules, RuleAxis::Vertical);
    let horizontals = merged(rules, RuleAxis::Horizontal);
    let grids = separate(
        vertical_groups(&verticals)
            .into_iter()
            .filter_map(|(top, bottom, xs)| grid_of(top, bottom, xs, &horizontals))
            .collect(),
    );
    if grids.is_empty() || text.is_empty() {
        return None;
    }
    if rescue {
        *text = std::mem::take(text)
            .into_iter()
            .flat_map(|item| cut_at_rules(&grids, &item).unwrap_or_else(|| vec![item]))
            .collect();
    }
    let mut inside: Vec<Vec<(usize, usize, usize)>> = grids.iter().map(|_| Vec::new()).collect();
    let mut declined = grids.iter().map(|_| false).collect::<Vec<bool>>();
    for (index, item) in text.iter().enumerate() {
        for (at, grid) in grids.iter().enumerate() {
            step();
            match locate(grid, item) {
                Some((column, row)) => {
                    inside[at].push((index, column, row));
                }
                None => declined[at] |= crowds(grid, item, rescue),
            }
        }
    }
    let mut ruled: Vec<(usize, Ruled)> = grids
        .iter()
        .enumerate()
        .filter(|(at, _)| !declined[*at])
        .filter_map(|(at, grid)| Some((at, ruled_table(text, grid, &inside[at], positioned)?)))
        .collect();
    ruled.sort_by_key(|(_, table)| table.members[0]);
    if ruled.is_empty() {
        return None;
    }
    let mut table_of = text.iter().map(|_| usize::MAX).collect::<Vec<usize>>();
    for (position, (_, table)) in ruled.iter().enumerate() {
        for member in &table.members {
            table_of[*member] = position;
        }
    }
    if let Some(runs) = existing {
        let covered = runs
            .tables
            .iter()
            .all(|(_, _, range)| range.clone().all(|index| table_of[index] != usize::MAX));
        let splits = runs.tables.iter().any(|(_, _, range)| {
            let mut seen = range.clone().map(|index| table_of[index]);
            let first = seen.next();
            seen.any(|table| Some(table) != first)
        });
        if !covered || !splits {
            return None;
        }
    }
    let mut slots: Vec<Option<TextItem>> = std::mem::take(text).into_iter().map(Some).collect();
    let mut tables = Vec::new();
    for (index, position) in table_of.iter().enumerate() {
        step();
        if *position == usize::MAX {
            text.extend(slots[index].take());
        } else if ruled[*position].1.members[0] == index {
            let start = text.len();
            for member in &ruled[*position].1.members {
                text.extend(slots[*member].take());
            }
            tables.push((*position, start..text.len()));
        }
    }
    let mut ruled: Vec<Option<Ruled>> = ruled.into_iter().map(|(_, table)| Some(table)).collect();
    Some(TableRuns {
        tables: tables
            .into_iter()
            .filter_map(|(position, range)| {
                let table = ruled[position].take()?;
                Some((table.table, table.bounds, range))
            })
            .collect(),
        header: Vec::new(),
    })
}
