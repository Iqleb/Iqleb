use std::ops::Range;

use harfrust::{Buffer, BufferFlags, ClusterLevel, Direction, Script, ShapeOptions, ShaperFont};
use icu_segmenter::options::LineBreakOptions;
use icu_segmenter::{GraphemeClusterSegmenter, LineSegmenter};
use unicode_bidi::{BidiInfo, Level};

use super::fonts::{face_for, faces, real_script};

pub(super) const FIT_SLACK: f32 = 0.5;

#[derive(Debug, Clone)]
pub(super) struct Glyph {
    pub(super) face: usize,
    pub(super) id: u16,
    pub(super) x: f32,
    pub(super) y: f32,
    pub(super) cluster: usize,
    pub(super) rtl: bool,
    pub(super) text: Option<Range<usize>>,
}

#[derive(Debug, Clone)]
pub(super) struct Line {
    pub(super) shown: Range<usize>,
    pub(super) paragraph: usize,
    pub(super) rtl: bool,
    pub(super) width: f32,
}

struct Item {
    range: Range<usize>,
    level: Level,
    face: usize,
    script: Option<Script>,
}

pub(super) struct Cell<'a> {
    text: &'a str,
    bidi: BidiInfo<'a>,
}

impl<'a> Cell<'a> {
    pub(super) fn new(text: &'a str) -> Self {
        Cell {
            text,
            bidi: BidiInfo::new(text, None),
        }
    }

    pub(super) fn lines(&self, max: f32, glyphs: &mut u64) -> Vec<Line> {
        let mut lines = Vec::new();
        for (index, paragraph) in self.bidi.paragraphs.iter().enumerate() {
            let end = content_end(self.text, paragraph.range.clone());
            let range = paragraph.range.start..end;
            let advances = self.advances(range.clone(), glyphs);
            let width = |a: usize, b: usize| {
                let b = a + self.text[a..b].trim_end().len();
                advances[b - range.start] - advances[a - range.start]
            };
            let rtl = paragraph.level.is_rtl();
            let push = |start: usize, stop: usize, lines: &mut Vec<Line>| {
                let stop = start + self.text[start..stop].trim_end().len();
                lines.push(Line {
                    width: width(start, stop),
                    shown: start..stop,
                    paragraph: index,
                    rtl,
                });
            };
            let text = &self.text[range.clone()];
            let breaks: Vec<usize> =
                LineSegmenter::new_for_non_complex_scripts(LineBreakOptions::default())
                    .segment_str(text)
                    .map(|at| range.start + at)
                    .filter(|&at| at > range.start)
                    .collect();
            let mut start = range.start;
            let mut next = 0;
            while start < end {
                let mut fit = None;
                while next < breaks.len() && width(start, breaks[next]) <= max + FIT_SLACK {
                    fit = Some(breaks[next]);
                    next += 1;
                }
                let stop = match fit {
                    Some(stop) => stop,
                    None => {
                        let limit = breaks.get(next).copied().unwrap_or(end);
                        let mut graphemes = GraphemeClusterSegmenter::new()
                            .segment_str(&self.text[start..limit])
                            .skip(1)
                            .map(|at| start + at);
                        let mut stop = graphemes.next().unwrap_or(limit);
                        for at in graphemes {
                            if width(start, at) > max + FIT_SLACK {
                                break;
                            }
                            stop = at;
                        }
                        if self.text[stop..limit].trim_end().is_empty() {
                            next += 1;
                            limit
                        } else {
                            stop
                        }
                    }
                };
                push(start, stop, &mut lines);
                start = stop;
            }
            if range.is_empty() {
                push(end, end, &mut lines);
            }
        }
        lines
    }

    pub(super) fn render(&self, line: &Line) -> (Vec<Glyph>, f32) {
        let mut glyphs = Vec::new();
        let mut pen = 0.0;
        let paragraph = &self.bidi.paragraphs[line.paragraph];
        let (levels, runs) = self.bidi.visual_runs(paragraph, line.shown.clone());
        for run in runs {
            let mut items = self.items(run.clone(), |at| levels[at]);
            if levels[run.start].is_rtl() {
                items.reverse();
            }
            for item in &items {
                self.shape(item, |glyph, advance| {
                    glyphs.push(Glyph {
                        x: pen + glyph.x,
                        ..glyph
                    });
                    pen += advance;
                });
            }
        }
        (glyphs, pen)
    }

    fn advances(&self, range: Range<usize>, glyphs: &mut u64) -> Vec<f32> {
        let mut by_byte = vec![0.0f32; range.len()];
        for item in self.items(range.clone(), |at| self.bidi.levels[at]) {
            self.shape(&item, |glyph, advance| {
                *glyphs += 1;
                by_byte[glyph.cluster - range.start] += advance;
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
        for (offset, c) in self.text[range.clone()].char_indices() {
            let at = range.start + offset;
            let level = level(at);
            let current = items
                .last()
                .filter(|item| item.level == level)
                .map(|item| item.face);
            let face = face_for(c, current);
            let script = real_script(c);
            match items.last_mut() {
                Some(item)
                    if item.level == level
                        && item.face == face
                        && (script.is_none() || item.script.is_none() || item.script == script) =>
                {
                    item.range.end = at + c.len_utf8();
                    item.script = item.script.or(script);
                }
                _ => items.push(Item {
                    range: at..at + c.len_utf8(),
                    level,
                    face,
                    script,
                }),
            }
        }
        items
    }

    fn shape(&self, item: &Item, mut emit: impl FnMut(Glyph, f32)) {
        let face = &faces()[item.face];
        let shaper = ShaperFont::new(&face.font);
        let mut buffer = Buffer::new();
        buffer.push_str(&self.text[item.range.clone()]);
        buffer.set_direction(if item.level.is_rtl() {
            Direction::RightToLeft
        } else {
            Direction::LeftToRight
        });
        buffer.set_script(item.script);
        buffer.guess_segment_properties();
        buffer.set_flags(BufferFlags::BEGINNING_OF_TEXT | BufferFlags::END_OF_TEXT);
        buffer.set_cluster_level(ClusterLevel::MonotoneCharacters);
        let plan = face.plan(buffer.direction(), buffer.script());
        let options = ShapeOptions::new().plan(Some(&plan));
        if harfrust::shape(&shaper, &mut buffer, options).is_err() {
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
                emit(
                    Glyph {
                        face: item.face,
                        id: u16::try_from(infos[index].glyph_id).unwrap_or(0),
                        x: position.x_offset as f32 * face.scale,
                        y: position.y_offset as f32 * face.scale,
                        cluster: item.range.start + cluster,
                        rtl: item.level.is_rtl(),
                        text: (index == carrier).then(|| {
                            item.range.start + cluster..item.range.start + end_of(cluster)
                        }),
                    },
                    position.x_advance as f32 * face.scale,
                );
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
