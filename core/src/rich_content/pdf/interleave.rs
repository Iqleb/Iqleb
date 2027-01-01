use super::*;

const MAX_LINE_EXTENTS: usize = 512;
const BASELINE_EM_PERCENT: i64 = 5;
const TOUCH_EM_PERCENT: i64 = 100;
const OVERLAP_EM_PERCENT: i64 = 10;
const WORD_GAP_EM_PERCENT: i64 = 15;

struct Piece<'a> {
    from: i64,
    to: i64,
    text: &'a str,
    faces: Vec<(usize, &'a Face)>,
}

pub(super) fn merge_interleaved(items: Vec<TextItem>) -> Vec<TextItem> {
    let baseline = |index: usize| items[index].y_emu + items[index].height_emu;
    let mut order: Vec<usize> = (0..items.len().min(MAX_PAGE_ELEMENTS)).collect();
    order.sort_by_key(|&index| (baseline(index), items[index].x_emu));
    let mut clusters: Vec<(Vec<usize>, i64)> = Vec::new();
    for index in order {
        #[cfg(test)]
        super::layout::page_work(1);
        let height = items[index].height_emu;
        let reaches = |(cluster, tallest): &(Vec<usize>, i64)| {
            (baseline(index) - baseline(cluster[0])) * 100
                <= (*tallest).max(height) * BASELINE_EM_PERCENT
        };
        match clusters.last_mut() {
            Some(cluster) if reaches(cluster) => {
                cluster.0.push(index);
                cluster.1 = cluster.1.max(height);
            }
            _ => clusters.push((vec![index], height)),
        }
    }
    let mut merged: Vec<Option<TextItem>> = items.into_iter().map(Some).collect();
    for (mut cluster, _) in clusters {
        cluster.sort_by_key(|&index| merged[index].as_ref().map_or(0, |item| item.x_emu));
        for members in touching_groups(&cluster, &merged) {
            let group: Vec<&TextItem> = members
                .iter()
                .filter_map(|&index| merged[index].as_ref())
                .collect();
            let Some(combined) = combine(&group) else {
                continue;
            };
            let keep = *members.iter().min().unwrap_or(&members[0]);
            for &index in &members {
                merged[index] = None;
            }
            merged[keep] = Some(combined);
        }
    }
    merged.into_iter().flatten().collect()
}

fn touching_groups(cluster: &[usize], items: &[Option<TextItem>]) -> Vec<Vec<usize>> {
    let mut groups: Vec<(Vec<usize>, i64, i64, bool)> = Vec::new();
    for &index in cluster {
        let Some(item) = items[index].as_ref() else {
            continue;
        };
        let end = item.x_emu + item.width_emu;
        match groups.last_mut() {
            Some(group)
                if (item.x_emu - group.1) * 100
                    <= item.height_emu.max(group.2) * TOUCH_EM_PERCENT =>
            {
                group.3 |= item.x_emu < group.1;
                group.1 = group.1.max(end);
                group.2 = group.2.max(item.height_emu);
                group.0.push(index);
            }
            _ => groups.push((vec![index], end, item.height_emu, false)),
        }
    }
    groups
        .into_iter()
        .filter(|group| group.3)
        .map(|group| group.0)
        .collect()
}

fn pieces(item: &TextItem) -> Option<Vec<Piece<'_>>> {
    if item
        .extents
        .iter()
        .map(|extent| extent.bytes)
        .sum::<usize>()
        != item.text.len()
    {
        return None;
    }
    let mut offset = 0;
    let mut found = Vec::with_capacity(item.extents.len().min(MAX_LINE_EXTENTS));
    for extent in &item.extents {
        let end = offset + extent.bytes;
        let text = item.text.get(offset..end)?;
        found.push(Piece {
            from: extent.from_emu,
            to: extent.to_emu,
            text,
            faces: faces_between(item, offset, end),
        });
        offset = end;
    }
    Some(found)
}

fn faces_between(item: &TextItem, from: usize, to: usize) -> Vec<(usize, &Face)> {
    #[cfg(test)]
    super::layout::page_work(item.faces.len());
    let mut start = 0;
    let mut sliced = Vec::new();
    for span in &item.faces {
        let end = start + span.bytes;
        let overlap = end.min(to).saturating_sub(start.max(from));
        if overlap > 0 {
            sliced.push((overlap, &span.face));
        }
        start = end;
    }
    sliced
}

fn combine(group: &[&TextItem]) -> Option<TextItem> {
    let height = group.iter().map(|item| item.height_emu).max()?;
    let mut all: Vec<Piece<'_>> = Vec::new();
    for item in group {
        all.extend(pieces(item)?);
    }
    all.sort_by_key(|piece| (piece.from, piece.to));
    let mut kept: Vec<Piece<'_>> = Vec::new();
    for piece in all {
        let mut piece = Some(piece);
        while let (Some(current), Some(last)) = (piece.as_ref(), kept.last()) {
            if (last.to - current.from) * 100 <= height * OVERLAP_EM_PERCENT {
                break;
            }
            if current.text.trim().is_empty() {
                piece = None;
            } else if last.text.trim().is_empty() {
                kept.pop();
            } else {
                return None;
            }
        }
        kept.extend(piece);
    }
    let mut text = String::new();
    let mut faces: Vec<FaceSpan> = Vec::new();
    let mut extents: Vec<Extent> = Vec::new();
    let push_faces = |faces: &mut Vec<FaceSpan>, spans: &[(usize, &Face)]| {
        for (bytes, face) in spans {
            match faces.last_mut() {
                Some(last) if last.face == **face => last.bytes += bytes,
                _ => faces.push(FaceSpan {
                    bytes: *bytes,
                    face: (*face).clone(),
                }),
            }
        }
    };
    for (index, piece) in kept.iter().enumerate() {
        if let Some(previous) = index.checked_sub(1).map(|before| &kept[before]) {
            let gap = piece.from - previous.to;
            if gap * 100 > height * WORD_GAP_EM_PERCENT
                && !text.ends_with(char::is_whitespace)
                && !piece.text.starts_with(char::is_whitespace)
            {
                text.push(' ');
                let spaced: Vec<(usize, &Face)> = previous
                    .faces
                    .last()
                    .copied()
                    .into_iter()
                    .map(|(_, face)| (1, face))
                    .collect();
                push_faces(&mut faces, &spaced);
                extents.push(Extent {
                    bytes: 1,
                    from_emu: previous.to,
                    to_emu: piece.from,
                });
            }
        }
        text.push_str(piece.text);
        push_faces(&mut faces, &piece.faces);
        extents.push(Extent {
            bytes: piece.text.len(),
            from_emu: piece.from,
            to_emu: piece.to,
        });
    }
    if extents.len() > MAX_LINE_EXTENTS {
        return None;
    }
    let first = group.iter().min_by_key(|item| item.x_emu)?;
    let end = group.iter().map(|item| item.x_emu + item.width_emu).max()?;
    Some(TextItem {
        text,
        x_emu: first.x_emu,
        y_emu: group.iter().map(|item| item.y_emu).min()?,
        width_emu: end - first.x_emu,
        height_emu: height,
        faces,
        extents,
        links: Vec::new(),
        mcid: first.mcid,
    })
}
