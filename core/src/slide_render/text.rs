use std::ops::Range;
use std::sync::Arc;

use harfrust::{Buffer, BufferFlags, ClusterLevel, Direction, Script, ShapeOptions, ShaperFont};
use icu_segmenter::options::LineBreakOptions;
use icu_segmenter::{GraphemeClusterSegmenter, LineSegmenter};
use unicode_bidi::{BidiInfo, Level, ParagraphInfo};

use super::fonts::{face_for, faces, real_script};
use super::scene::PlacedGlyph;
use crate::rich_content::RgbColor;

const FIT_SLACK: f32 = 0.5;
pub(super) const TAB_STOP: f32 = 72.0;
pub(super) const MAX_PARAGRAPH_CHARACTERS: u64 = 1_000_000;
const MAX_PARAGRAPH_BYTES: usize = 4 * MAX_PARAGRAPH_CHARACTERS as usize;

#[cfg(test)]
thread_local! {
    static STEPS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
fn count_steps(steps: usize) {
    STEPS.with(|total| total.set(total.get() + steps));
}

#[cfg(test)]
mod tests;

#[derive(Clone, Debug)]
pub(super) struct Style {
    pub(super) chain: Vec<usize>,
    pub(super) size: f32,
    pub(super) color: RgbColor,
    pub(super) underline: bool,
    pub(super) strikethrough: bool,
    pub(super) link: Option<Arc<str>>,
    pub(super) rise: f32,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Tabs {
    pub(super) stops: Vec<f32>,
    pub(super) first: f32,
    pub(super) rest: f32,
}

impl Tabs {
    fn next(&self, pen: f32, offset: f32) -> f32 {
        if self.stops.is_empty() {
            return next_tab_stop(pen);
        }
        let from = offset + pen;
        let at = self
            .stops
            .iter()
            .copied()
            .find(|stop| *stop > from + 0.01)
            .unwrap_or_else(|| next_tab_stop(from));
        at - offset
    }
}

#[derive(Debug)]
pub(super) struct Block {
    pub(super) text: String,
    pub(super) spans: Vec<(Range<usize>, usize)>,
    pub(super) styles: Vec<Style>,
    pub(super) rtl: bool,
    pub(super) tabs: Tabs,
}

#[derive(Debug)]
pub(super) struct Placed {
    pub(super) x: f32,
    pub(super) width: f32,
    pub(super) style: usize,
    pub(super) face: usize,
    pub(super) size: f32,
    pub(super) color: RgbColor,
    pub(super) underline: bool,
    pub(super) strikethrough: bool,
    pub(super) link: Option<Arc<str>>,
    pub(super) rise: f32,
    pub(super) rtl: bool,
    pub(super) source: String,
    pub(super) glyphs: Vec<PlacedGlyph>,
}

#[derive(Debug)]
pub(super) struct LaidLine {
    pub(super) width: f32,
    pub(super) rtl: bool,
    pub(super) ascent: f32,
    pub(super) height: f32,
    pub(super) items: Vec<Placed>,
}

#[derive(Debug, Default)]
pub(super) struct Laid {
    pub(super) lines: Vec<LaidLine>,
    pub(super) missing: Vec<char>,
}

#[derive(Debug)]
pub(super) struct GlyphBudgetExceeded;

struct Item {
    range: Range<usize>,
    level: Level,
    face: usize,
    script: Option<Script>,
    style: usize,
    tab: bool,
}

struct Shaped {
    id: u16,
    dx: f32,
    dy: f32,
    advance: f32,
    cluster: usize,
    text: Option<Range<usize>>,
}

pub(super) fn next_tab_stop(pen: f32) -> f32 {
    ((pen / TAB_STOP).floor() + 1.0) * TAB_STOP
}

pub(super) fn lay_out(
    block: &Block,
    max_width: impl Fn(usize) -> f32,
    line_scale: f32,
    glyphs: &mut u64,
    glyph_limit: u64,
) -> Result<Laid, GlyphBudgetExceeded> {
    let layout = Layout {
        block,
        bidi: BidiInfo::new(
            &block.text,
            Some(if block.rtl {
                Level::rtl()
            } else {
                Level::ltr()
            }),
        ),
    };
    let mut laid = Laid::default();
    if block.text.is_empty() {
        let style = &block.styles[0];
        let face = &faces()[style.chain.first().copied().unwrap_or(0)];
        let ascent = face.ascent * style.size / 1000.0;
        let descent = -face.descent * style.size / 1000.0;
        laid.lines.push(LaidLine {
            width: 0.0,
            rtl: block.rtl,
            ascent: ascent * line_scale,
            height: (ascent + descent) * line_scale,
            items: Vec::new(),
        });
        return Ok(laid);
    }
    let mut ranges = Vec::new();
    for (index, paragraph) in layout.bidi.paragraphs.iter().enumerate() {
        let end = content_end(&block.text, paragraph.range.clone());
        let range = paragraph.range.start..end;
        let advances = layout.advances(range.clone(), glyphs);
        if *glyphs > glyph_limit {
            return Err(GlyphBudgetExceeded);
        }
        let text = &block.text[range.clone()];
        let visible_ends = visible_ends(text);
        let visible = |at: usize| range.start + visible_ends[at - range.start];
        let width = |a: usize, b: usize| {
            advances[a.max(visible(b)) - range.start] - advances[a - range.start]
        };
        let breaks: Vec<usize> =
            LineSegmenter::new_for_non_complex_scripts(LineBreakOptions::default())
                .segment_str(text)
                .map(|at| range.start + at)
                .filter(|&at| at > range.start)
                .collect();
        let mut start = range.start;
        let mut next = 0;
        let push = |start: usize, stop: usize, ranges: &mut Vec<(usize, Range<usize>)>| {
            ranges.push((index, start..start.max(visible(stop))));
        };
        while start < end {
            let max = max_width(ranges.len()) + FIT_SLACK;
            let mut fit = None;
            while next < breaks.len() && width(start, breaks[next]) <= max {
                fit = Some(breaks[next]);
                next += 1;
            }
            let stop = match fit {
                Some(stop) => stop,
                None => {
                    let limit = breaks.get(next).copied().unwrap_or(end);
                    let mut graphemes = GraphemeClusterSegmenter::new()
                        .segment_str(&block.text[start..limit])
                        .skip(1)
                        .map(|at| start + at);
                    let mut stop = graphemes.next().unwrap_or(limit);
                    for at in graphemes {
                        if width(start, at) > max {
                            break;
                        }
                        stop = at;
                    }
                    if visible(limit) <= stop {
                        next += 1;
                        limit
                    } else {
                        stop
                    }
                }
            };
            push(start, stop, &mut ranges);
            start = stop;
        }
        if range.is_empty() {
            push(end, end, &mut ranges);
        }
    }
    for (paragraph, shown) in ranges {
        let offset = if laid.lines.is_empty() {
            block.tabs.first
        } else {
            block.tabs.rest
        };
        let line = layout.render(paragraph, shown, line_scale, offset, glyphs);
        if *glyphs > glyph_limit {
            return Err(GlyphBudgetExceeded);
        }
        laid.lines.push(line);
    }
    for line in &laid.lines {
        for placed in &line.items {
            for glyph in &placed.glyphs {
                if let (0, Some((from, to))) = (glyph.id, glyph.text) {
                    laid.missing.extend(placed.source[from..to].chars());
                }
            }
        }
    }
    Ok(laid)
}

fn visible_ends(text: &str) -> Vec<usize> {
    #[cfg(test)]
    count_steps(text.len());
    let mut visible = 0;
    let mut ends = vec![0];
    for (at, c) in text.char_indices() {
        let end = at + c.len_utf8();
        if !c.is_whitespace() {
            visible = end;
        }
        while ends.len() <= end {
            ends.push(visible);
        }
    }
    ends
}

struct Layout<'a> {
    block: &'a Block,
    bidi: BidiInfo<'a>,
}

impl Layout<'_> {
    fn style_at(&self, at: usize) -> usize {
        let index = self
            .block
            .spans
            .partition_point(|(range, _)| range.end <= at);
        self.block.spans.get(index).map_or(0, |(_, style)| *style)
    }

    fn line_runs(
        &self,
        paragraph: &ParagraphInfo,
        shown: &Range<usize>,
    ) -> (Vec<Level>, Vec<Range<usize>>) {
        if shown.is_empty() {
            return Default::default();
        }
        #[cfg(test)]
        count_steps(shown.len());
        BidiInfo {
            text: &self.block.text[shown.clone()],
            original_classes: self.bidi.original_classes[shown.clone()].to_vec(),
            levels: self.bidi.levels[shown.clone()].to_vec(),
            paragraphs: Vec::new(),
        }
        .visual_runs(paragraph, 0..shown.len())
    }

    fn render(
        &self,
        paragraph: usize,
        shown: Range<usize>,
        line_scale: f32,
        offset: f32,
        glyph_count: &mut u64,
    ) -> LaidLine {
        let paragraph = &self.bidi.paragraphs[paragraph];
        let rtl = paragraph.level.is_rtl();
        let mut placed = Vec::new();
        let mut pen = 0.0f32;
        let (levels, runs) = self.line_runs(paragraph, &shown);
        for run in runs {
            let run_start = shown.start + run.start;
            let mut items = self.items(run_start..shown.start + run.end, |at| {
                levels[at - shown.start]
            });
            if levels[run.start].is_rtl() {
                items.reverse();
            }
            for item in &items {
                if item.tab {
                    pen = self.block.tabs.next(pen, offset);
                    continue;
                }
                let start = pen;
                let mut glyphs = Vec::new();
                self.shape(item, |glyph| {
                    *glyph_count += 1;
                    glyphs.push(PlacedGlyph {
                        id: glyph.id,
                        x: pen + glyph.dx,
                        y: glyph.dy,
                        text: glyph.text.map(|text| {
                            (text.start - item.range.start, text.end - item.range.start)
                        }),
                    });
                    pen += glyph.advance;
                });
                for glyph in &mut glyphs {
                    glyph.x -= start;
                }
                let style = &self.block.styles[item.style];
                placed.push(Placed {
                    x: start,
                    width: pen - start,
                    style: item.style,
                    face: item.face,
                    size: style.size,
                    color: style.color,
                    underline: style.underline,
                    strikethrough: style.strikethrough,
                    link: style.link.clone(),
                    rise: style.rise,
                    rtl: item.level.is_rtl(),
                    source: self.block.text[item.range.clone()].to_owned(),
                    glyphs,
                });
            }
        }
        let faces = faces();
        let metrics = |style: usize, _face: usize| {
            let style = &self.block.styles[style];
            let primary = &faces[style.chain.first().copied().unwrap_or(0)];
            (
                (primary.ascent * style.size / 1000.0 + style.rise).max(0.0),
                (-primary.descent * style.size / 1000.0 - style.rise).max(0.0),
            )
        };
        let (ascent, descent) = if placed.is_empty() {
            let style = self.style_at(shown.start);
            let face = self.block.styles[style].chain.first().copied().unwrap_or(0);
            metrics(style, face)
        } else {
            placed.iter().fold((0.0f32, 0.0f32), |(a, d), item| {
                let (ia, id) = metrics(item.style, item.face);
                (a.max(ia), d.max(id))
            })
        };
        LaidLine {
            width: pen,
            rtl,
            ascent: ascent * line_scale,
            height: (ascent + descent) * line_scale,
            items: placed,
        }
    }

    fn advances(&self, range: Range<usize>, glyphs: &mut u64) -> Vec<f32> {
        let mut by_byte = Vec::new();
        by_byte.resize(range.len().min(MAX_PARAGRAPH_BYTES), 0.0f32);
        let mut pen = 0.0f32;
        for item in self.items(range.clone(), |at| self.bidi.levels[at]) {
            if item.tab {
                let advance = self.block.tabs.next(pen, self.block.tabs.first) - pen;
                by_byte[item.range.start - range.start] += advance;
                pen += advance;
                continue;
            }
            self.shape(&item, |glyph| {
                *glyphs += 1;
                by_byte[glyph.cluster - range.start] += glyph.advance;
                pen += glyph.advance;
            });
        }
        std::iter::once(0.0)
            .chain(by_byte.iter().scan(0.0, |sum, advance| {
                *sum += advance;
                Some(*sum)
            }))
            .collect()
    }

    fn items(&self, range: Range<usize>, level: impl Fn(usize) -> Level) -> Vec<Item> {
        let mut items: Vec<Item> = Vec::new();
        for (offset, c) in self.block.text[range.clone()].char_indices() {
            let at = range.start + offset;
            let level = level(at);
            let style = self.style_at(at);
            let end = at + c.len_utf8();
            if c == '\t' {
                items.push(Item {
                    range: at..end,
                    level,
                    face: 0,
                    script: None,
                    style,
                    tab: true,
                });
                continue;
            }
            let chain = &self.block.styles[style].chain;
            let current = items
                .last()
                .filter(|item| item.level == level && item.style == style && !item.tab)
                .map(|item| item.face);
            let face = face_for(c, current, chain);
            let script = real_script(c);
            match items.last_mut() {
                Some(item)
                    if !item.tab
                        && item.level == level
                        && item.style == style
                        && item.face == face
                        && (script.is_none() || item.script.is_none() || item.script == script) =>
                {
                    item.range.end = end;
                    item.script = item.script.or(script);
                }
                _ => items.push(Item {
                    range: at..end,
                    level,
                    face,
                    script,
                    style,
                    tab: false,
                }),
            }
        }
        items
    }

    fn shape(&self, item: &Item, mut emit: impl FnMut(Shaped)) {
        let face = &faces()[item.face];
        let factor = self.block.styles[item.style].size / face.units_per_em;
        let shaper = ShaperFont::new(&face.font);
        let mut buffer = Buffer::new();
        buffer.push_str(&self.block.text[item.range.clone()]);
        buffer.set_direction(if item.level.is_rtl() {
            Direction::RightToLeft
        } else {
            Direction::LeftToRight
        });
        buffer.set_script(item.script);
        buffer.guess_segment_properties();
        buffer.set_flags(BufferFlags::BEGINNING_OF_TEXT | BufferFlags::END_OF_TEXT);
        buffer.set_cluster_level(ClusterLevel::MonotoneCharacters);
        if harfrust::shape(&shaper, &mut buffer, ShapeOptions::new()).is_err() {
            return;
        }
        let mut starts: Vec<usize> = buffer
            .glyph_infos()
            .iter()
            .map(|info| info.cluster as usize)
            .collect();
        starts.sort_unstable();
        starts.dedup();
        let end_of = |start: usize| {
            let index = starts.partition_point(|&at| at <= start);
            starts.get(index).copied().unwrap_or(item.range.len())
        };
        let infos = buffer.glyph_infos();
        let positions = buffer.glyph_positions();
        let mut first = 0;
        for group in infos.chunk_by(|a, b| a.cluster == b.cluster) {
            let cluster = group[0].cluster as usize;
            let carrier = (first..first + group.len())
                .rev()
                .max_by_key(|&index| positions[index].x_advance)
                .unwrap_or(first);
            for index in first..first + group.len() {
                let position = positions[index];
                emit(Shaped {
                    id: u16::try_from(infos[index].glyph_id).unwrap_or(0),
                    dx: position.x_offset as f32 * factor,
                    dy: -(position.y_offset as f32) * factor,
                    advance: position.x_advance as f32 * factor,
                    cluster: item.range.start + cluster,
                    text: (index == carrier)
                        .then(|| item.range.start + cluster..item.range.start + end_of(cluster)),
                });
            }
            first += group.len();
        }
    }
}

fn content_end(text: &str, range: Range<usize>) -> usize {
    range.start
        + text[range]
            .trim_end_matches(|c| unicode_bidi::bidi_class(c) == unicode_bidi::BidiClass::B)
            .len()
}
