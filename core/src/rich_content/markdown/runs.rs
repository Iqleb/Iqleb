use super::*;

const MAX_PREALLOCATED_RUNS: usize = 64 * 1024;

pub(super) fn trim_trailing_line_breaks(runs: &mut Vec<Run>) -> bool {
    let mut trimmed = false;
    while let Some(last) = runs.last_mut() {
        let kept = last.text.trim_end_matches(['\r', '\n']).len();
        if kept == last.text.len() {
            break;
        }
        trimmed = true;
        last.text.truncate(kept);
        if kept > 0 {
            break;
        }
        runs.pop();
    }
    trimmed
}

pub(super) fn without_inline_images(runs: &[Run]) -> Vec<Run> {
    let mut kept: Vec<Run> = Vec::with_capacity(runs.len().min(MAX_PREALLOCATED_RUNS));
    let mut cut = false;
    for run in runs {
        if run.image.is_some() {
            cut = true;
            continue;
        }
        if run.text.is_empty() {
            continue;
        }
        let mut run = run.clone();
        if cut {
            cut = false;
            let after_space = kept
                .iter()
                .rev()
                .find(|run| !run.text.is_empty())
                .is_none_or(|run| run.text.ends_with([' ', '\n']));
            if after_space && run.text.starts_with(' ') {
                run.text.remove(0);
            }
        }
        kept.push(run);
    }
    if cut {
        if let Some(last) = kept.iter_mut().rev().find(|run| !run.text.is_empty()) {
            if last.text.ends_with(' ') {
                last.text.pop();
            }
        }
    }
    kept
}

pub(super) fn merge_adjacent_runs(runs: &[Run]) -> Vec<Run> {
    let mut merged: Vec<Run> = Vec::with_capacity(runs.len().min(MAX_PREALLOCATED_RUNS));
    for run in runs {
        match merged.last_mut() {
            Some(last)
                if last.style.name == run.style.name
                    && last.style.bold == run.style.bold
                    && last.style.italic == run.style.italic
                    && last.style.strikethrough == run.style.strikethrough
                    && last.style.direction == run.style.direction
                    && last.link == run.link =>
            {
                last.text.push_str(&run.text);
                last.style.underline |= run.style.underline;
                last.style.font_family = last
                    .style
                    .font_family
                    .take()
                    .or_else(|| run.style.font_family.clone());
                last.style.font_size_half_points = last
                    .style
                    .font_size_half_points
                    .or(run.style.font_size_half_points);
                last.style.color = last.style.color.or(run.style.color);
            }
            _ => merged.push(run.clone()),
        }
    }
    merged
}

pub(super) fn drop_line_feed_after_split_carriage_return(runs: &mut [Run]) {
    let mut pending_carriage_return = false;
    for run in runs {
        let mut consumed = false;
        if pending_carriage_return {
            if let Some(rest) = run.text.strip_prefix('\n') {
                run.text = rest.to_string();
                consumed = true;
            }
        }
        if !run.text.is_empty() {
            pending_carriage_return = run.text.ends_with('\r');
        } else if consumed {
            pending_carriage_return = false;
        }
    }
}
