use super::*;

const GUTTER_EM: i64 = 2;
const MIN_LINES: usize = 4;
const MIN_AVERAGE_WIDTH_EM: i64 = 4;
const MAX_PITCH_RATIO: i64 = 4;

#[cfg(test)]
thread_local! {
    pub(super) static PROSE_COLUMN_STEPS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

pub(super) fn prose_columns(text: &[TextItem], page_width: i64) -> Option<Vec<TextItem>> {
    let items: Vec<&TextItem> = text
        .iter()
        .filter(|item| !item.text.trim().is_empty())
        .collect();
    let crowded = vertically_shared(&items);
    let mut ordered = Vec::new();
    let mut band: Vec<&TextItem> = Vec::new();
    let mut columns_found = false;
    for item in &items {
        if item.width_emu.saturating_mul(2) > page_width {
            #[cfg(test)]
            PROSE_COLUMN_STEPS.set(PROSE_COLUMN_STEPS.get() + 1);
            if crowded.contains(&(*item as *const TextItem)) {
                return None;
            }
            columns_found |= read_band(std::mem::take(&mut band), &mut ordered)?;
            ordered.push((*item).clone());
        } else {
            band.push(item);
        }
    }
    columns_found |= read_band(band, &mut ordered)?;
    columns_found.then_some(ordered)
}

fn vertically_shared(items: &[&TextItem]) -> std::collections::HashSet<*const TextItem> {
    let bottom = |item: &TextItem| item.y_emu.saturating_add(item.height_emu);
    let mut spans: Vec<&TextItem> = items
        .iter()
        .copied()
        .filter(|item| bottom(item) > item.y_emu)
        .collect();
    spans.sort_by_key(|item| item.y_emu);
    let mut shared = std::collections::HashSet::new();
    let mut reach = i64::MIN;
    for (at, item) in spans.iter().enumerate() {
        let later = spans
            .get(at + 1)
            .is_some_and(|next| next.y_emu < bottom(item));
        if reach > item.y_emu || later {
            shared.insert(*item as *const TextItem);
        }
        reach = reach.max(bottom(item));
    }
    shared
}

fn read_band(mut band: Vec<&TextItem>, ordered: &mut Vec<TextItem>) -> Option<bool> {
    if band.is_empty() {
        return Some(false);
    }
    band.sort_by_key(|item| (item.x_emu, item.y_emu));
    let mut columns: Vec<Vec<&TextItem>> = Vec::new();
    let mut right = i64::MIN;
    for item in band {
        let gutter = item.height_emu.saturating_mul(GUTTER_EM);
        match columns.last_mut() {
            Some(column) if item.x_emu <= right.saturating_add(gutter) => {
                right = right.max(item.x_emu.saturating_add(item.width_emu));
                column.push(item);
            }
            _ => {
                right = item.x_emu.saturating_add(item.width_emu);
                columns.push(vec![item]);
            }
        }
    }
    if columns.len() == 1 {
        let mut single: Vec<TextItem> = columns[0].iter().map(|item| (*item).clone()).collect();
        single.sort_by_key(|item| (item.y_emu, item.x_emu));
        if side_by_side(&single) {
            return None;
        }
        ordered.extend(single);
        return Some(false);
    }
    for column in &mut columns {
        column.sort_by_key(|item| (item.y_emu, item.x_emu));
        if !flows_as_prose(column) {
            return None;
        }
    }
    for pair in columns.windows(2) {
        if !share_vertical_space(&pair[0], &pair[1]) || rows_line_up(&pair[0], &pair[1]) {
            return None;
        }
    }
    ordered.extend(columns.into_iter().flatten().cloned());
    Some(true)
}

fn flows_as_prose(column: &[&TextItem]) -> bool {
    if column.len() < MIN_LINES {
        return false;
    }
    let height = column.iter().map(|item| item.height_emu).max().unwrap_or(0);
    let total_width: i64 = column.iter().map(|item| item.width_emu).sum();
    if total_width / (column.len() as i64) < height.saturating_mul(MIN_AVERAGE_WIDTH_EM) {
        return false;
    }
    let mut pitches: Vec<i64> = column
        .windows(2)
        .map(|pair| pair[1].y_emu - pair[0].y_emu)
        .collect();
    if pitches
        .iter()
        .zip(column.windows(2))
        .any(|(pitch, pair)| *pitch * 2 <= pair[0].height_emu.min(pair[1].height_emu))
    {
        return false;
    }
    pitches.sort_unstable();
    let median = pitches[pitches.len() / 2];
    if pitches[pitches.len() - 1] > median.saturating_mul(MAX_PITCH_RATIO) {
        return false;
    }
    let slack = height / 2;
    let mut xs: Vec<i64> = column.iter().map(|item| item.x_emu).collect();
    xs.sort_unstable();
    let shared = if slack < 0 {
        0
    } else {
        xs.iter()
            .map(|x| {
                #[cfg(test)]
                PROSE_COLUMN_STEPS.set(PROSE_COLUMN_STEPS.get() + 1);
                xs.partition_point(|other| *other <= x.saturating_add(slack))
                    - xs.partition_point(|other| *other < x.saturating_sub(slack))
            })
            .max()
            .unwrap_or(0)
    };
    shared * 2 > column.len()
}

fn share_vertical_space(left: &[&TextItem], right: &[&TextItem]) -> bool {
    let span = |column: &[&TextItem]| {
        let last = column[column.len() - 1];
        (column[0].y_emu, last.y_emu.saturating_add(last.height_emu))
    };
    let (left_top, left_bottom) = span(left);
    let (right_top, right_bottom) = span(right);
    let shared = left_bottom.min(right_bottom) - left_top.max(right_top);
    let shorter = (left_bottom - left_top).min(right_bottom - right_top);
    shared * 2 >= shorter
}

fn rows_line_up(left: &[&TextItem], right: &[&TextItem]) -> bool {
    let (few, many) = if left.len() <= right.len() {
        (left, right)
    } else {
        (right, left)
    };
    let matched = few
        .iter()
        .filter(|item| {
            #[cfg(test)]
            PROSE_COLUMN_STEPS.set(PROSE_COLUMN_STEPS.get() + 1);
            let tolerance = item.height_emu / 2;
            let first =
                many.partition_point(|other| other.y_emu < item.y_emu.saturating_sub(tolerance));
            tolerance >= 0
                && many
                    .get(first)
                    .is_some_and(|other| other.y_emu <= item.y_emu.saturating_add(tolerance))
        })
        .count();
    matched * 2 >= few.len()
}
