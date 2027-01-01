use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::{self, Write};

use harfrust::font::glyph::outline::{DrawMemory, DrawOptions, PathSink};
use subsetter::GlyphRemapper;

use super::fonts::{faces, FACE_COUNT};
use super::layout::{text_width, Page, Plan, BASELINE, FONT_SIZE, LINE_HEIGHT, PAD_X, PAD_Y};
use super::shape::Cell;
use super::values::Table;
use crate::image_pdf::writer::{real, Filter, ObjectId, PdfWriter};

pub(super) const LISTED_MISSING: usize = 20;

#[derive(Default)]
pub(super) struct Missing {
    pub(super) count: u64,
    pub(super) outside_cjk: u64,
    pub(super) first: Vec<(char, usize)>,
}

fn is_cjk_or_hangul(c: char) -> bool {
    matches!(u32::from(c),
        0x1100..=0x11FF | 0x2E80..=0x2FDF | 0x3000..=0x30FF | 0x3100..=0x318F
        | 0x31F0..=0x33FF | 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xA960..=0xA97F
        | 0xAC00..=0xD7FF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF | 0x20000..=0x3FFFF)
}

struct Used {
    object: ObjectId,
    remapper: GlyphRemapper,
    codes: BTreeMap<(u16, String), u16>,
    cids: Vec<(u16, String)>,
}

pub(super) struct Emitter<W: Write> {
    pdf: PdfWriter<W>,
    pages: ObjectId,
    resources: ObjectId,
    kids: Vec<ObjectId>,
    used: [Option<Used>; FACE_COUNT],
    missing: Missing,
}

impl<W: Write> Emitter<W> {
    pub(super) fn new(out: W) -> io::Result<Self> {
        let mut pdf = PdfWriter::new(out)?;
        let pages = pdf.reserve();
        let resources = pdf.reserve();
        Ok(Emitter {
            pdf,
            pages,
            resources,
            kids: Vec::new(),
            used: Default::default(),
            missing: Missing::default(),
        })
    }

    pub(super) fn page(&mut self, table: &Table, plan: &Plan, page: &Page) -> io::Result<()> {
        let number = self.kids.len() + 1;
        let mut content = String::new();
        if let Some(heading) = &plan.heading {
            let width = plan.width - 2.0 * plan.margin;
            self.cell(
                &mut content,
                &heading.text,
                (plan.margin, plan.height - plan.margin, width),
                plan.right_to_left,
                number,
            );
        }
        if let Some(band) = plan.bands.get(page.band) {
            let rows: Vec<usize> = page
                .header
                .then_some(0)
                .into_iter()
                .chain(page.rows.clone())
                .collect();
            let heights: Vec<f32> = rows.iter().map(|&row| plan.row_height(row, band)).collect();
            let mut order: Vec<usize> = band.clone().collect();
            if plan.right_to_left {
                order.reverse();
            }
            let widths: Vec<f32> = order.iter().map(|&column| plan.columns[column]).collect();
            let left = if plan.right_to_left {
                plan.width - plan.margin - widths.iter().sum::<f32>()
            } else {
                plan.margin
            };
            let top = plan.height - plan.margin - plan.heading_height();
            let right = left + widths.iter().sum::<f32>();
            let bottom = top - heights.iter().sum::<f32>();
            if page.header {
                let _ = writeln!(
                    content,
                    "0.92 g {} {} {} {} re f",
                    real(left.into()),
                    real((top - heights[0]).into()),
                    real((right - left).into()),
                    real(heights[0].into())
                );
            }
            content.push_str("0.6 G 0.4 w\n");
            let mut y = top;
            for height in std::iter::once(0.0).chain(heights.iter().copied()) {
                y -= height;
                line(&mut content, left, y, right, y);
            }
            let mut x = left;
            for width in std::iter::once(0.0).chain(widths.iter().copied()) {
                x += width;
                line(&mut content, x, top, x, bottom);
            }
            content.push_str("0 g\n");
            let mut y = top;
            for (&row, height) in rows.iter().zip(&heights) {
                let mut x = left;
                for (&column, &width) in order.iter().zip(&widths) {
                    let text = table.cell(row, column);
                    self.cell(
                        &mut content,
                        text,
                        (x, y, width),
                        plan.right_to_left,
                        number,
                    );
                    x += width;
                }
                y -= height;
            }
        }
        let stream = self.pdf.reserve();
        self.pdf.stream(stream, "", Filter::Flate, |out| {
            out.write_all(content.as_bytes())
        })?;
        let object = self.pdf.reserve();
        self.pdf.object(
            object,
            &format!(
                "<< /Type /Page /Parent {} /MediaBox [0 0 {} {}] /Resources {} /Contents {stream} >>",
                self.pages,
                real(plan.width.into()),
                real(plan.height.into()),
                self.resources
            ),
        )?;
        self.kids.push(object);
        Ok(())
    }

    fn cell(
        &mut self,
        content: &mut String,
        text: &str,
        (x, y, width): (f32, f32, f32),
        right_aligned: bool,
        page: usize,
    ) {
        let cell = Cell::new(text);
        for (index, line) in cell.lines(text_width(width), &mut 0).iter().enumerate() {
            let (glyphs, advance) = cell.render(line);
            let baseline = y - PAD_Y - BASELINE - index as f32 * LINE_HEIGHT;
            let start = if line.rtl || right_aligned {
                x + width - PAD_X - advance * FONT_SIZE / 1000.0
            } else {
                x + PAD_X
            };
            content.push_str("BT\n");
            let mut paths = String::new();
            let mut face = None;
            let mut reversed = false;
            for glyph in &glyphs {
                if glyph.rtl != reversed {
                    reversed = glyph.rtl;
                    content.push_str(if reversed {
                        "/ReversedChars BMC\n"
                    } else {
                        "EMC\n"
                    });
                }
                if face != Some(glyph.face) {
                    face = Some(glyph.face);
                    let _ = writeln!(content, "/F{} {} Tf", glyph.face, real(FONT_SIZE.into()));
                }
                let origin = (
                    start + glyph.x * FONT_SIZE / 1000.0,
                    baseline + glyph.y * FONT_SIZE / 1000.0,
                );
                let Some(source) = glyph.text.clone().map(|range| &text[range]) else {
                    outline(&mut paths, glyph.face, glyph.id, origin);
                    continue;
                };
                if glyph.id == 0 {
                    for c in source.chars() {
                        self.missing.count += 1;
                        if !is_cjk_or_hangul(c) {
                            self.missing.outside_cjk += 1;
                        }
                        if self.missing.first.len() < LISTED_MISSING {
                            self.missing.first.push((c, page));
                        }
                    }
                }
                let code = self.code(glyph.face, glyph.id, source);
                let _ = writeln!(
                    content,
                    "1 0 0 1 {} {} Tm <{code:04X}> Tj",
                    real(origin.0.into()),
                    real(origin.1.into())
                );
            }
            if reversed {
                content.push_str("EMC\n");
            }
            content.push_str("ET\n");
            content.push_str(&paths);
        }
    }

    fn code(&mut self, face: usize, glyph: u16, text: &str) -> u16 {
        let used = self.used[face].get_or_insert_with(|| Used {
            object: self.pdf.reserve(),
            remapper: GlyphRemapper::new(),
            codes: BTreeMap::new(),
            cids: Vec::new(),
        });
        let gid = used.remapper.remap(glyph);
        let text = if glyph == 0 { "\u{FFFD}" } else { text };
        let key = (gid, text.to_string());
        if let Some(&code) = used.codes.get(&key) {
            return code;
        }
        let code = u16::try_from(used.cids.len()).unwrap_or(0);
        used.cids.push(key.clone());
        used.codes.insert(key, code);
        code
    }

    pub(super) fn finish(mut self, cancelled: &dyn Fn() -> bool) -> io::Result<(W, Missing)> {
        let mut fonts = String::new();
        for face in 0..FACE_COUNT {
            let Some(used) = self.used[face].take() else {
                continue;
            };
            if cancelled() {
                return Err(io::ErrorKind::Interrupted.into());
            }
            let _ = write!(fonts, " /F{face} {}", used.object);
            self.font(face, used)?;
        }
        self.pdf
            .object(self.resources, &format!("<< /Font <<{fonts} >> >>"))?;
        let kids: Vec<String> = self.kids.iter().map(ToString::to_string).collect();
        self.pdf.object(
            self.pages,
            &format!(
                "<< /Type /Pages /Kids [{}] /Count {} >>",
                kids.join(" "),
                self.kids.len()
            ),
        )?;
        let catalog = self.pdf.reserve();
        self.pdf.object(
            catalog,
            &format!("<< /Type /Catalog /Pages {} >>", self.pages),
        )?;
        Ok((self.pdf.finish(catalog)?, self.missing))
    }

    fn font(&mut self, face: usize, used: Used) -> io::Result<()> {
        let source = &faces()[face];
        let data = subsetter::subset(source.data, 0, &used.remapper)
            .map_err(|e| io::Error::other(format!("{e:?}")))?;
        let gids: Vec<u16> = used.remapper.remapped_gids().collect();
        let base = format!("{}+{}", subset_tag(face, &gids), source.name);
        let file = self.pdf.reserve();
        self.pdf.stream(
            file,
            &format!("/Length1 {}", data.len()),
            Filter::Flate,
            |out| out.write_all(&data),
        )?;
        let [x_min, y_min, x_max, y_max] = source.bounds.map(|value| value.round() as i64);
        let descriptor = self.pdf.reserve();
        self.pdf.object(
            descriptor,
            &format!(
                "<< /Type /FontDescriptor /FontName /{base} /Flags 4 /FontBBox [{x_min} {y_min} {x_max} {y_max}] \
                 /ItalicAngle 0 /Ascent {} /Descent {} /CapHeight {} /StemV 80 /FontFile2 {file} >>",
                source.ascent.round() as i64,
                source.descent.round() as i64,
                source.ascent.round() as i64
            ),
        )?;
        let widths: Vec<String> = used
            .cids
            .iter()
            .map(|(gid, _)| (source.advance(gids[usize::from(*gid)]).round() as i64).to_string())
            .collect();
        let map = self.pdf.reserve();
        self.pdf.stream(map, "", Filter::Flate, |out| {
            used.cids
                .iter()
                .try_for_each(|(gid, _)| out.write_all(&gid.to_be_bytes()))
        })?;
        let cid = self.pdf.reserve();
        self.pdf.object(
            cid,
            &format!(
                "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /{base} \
                 /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> \
                 /FontDescriptor {descriptor} /W [0 [{}]] /CIDToGIDMap {map} >>",
                widths.join(" ")
            ),
        )?;
        let cmap = self.pdf.reserve();
        self.pdf.stream(cmap, "", Filter::Flate, |out| {
            out.write_all(to_unicode(&used.cids).as_bytes())
        })?;
        self.pdf.object(
            used.object,
            &format!(
                "<< /Type /Font /Subtype /Type0 /BaseFont /{base} /Encoding /Identity-H \
                 /DescendantFonts [{cid}] /ToUnicode {cmap} >>"
            ),
        )
    }
}

pub(super) fn outline(paths: &mut String, face: usize, glyph: u16, origin: (f32, f32)) {
    let source = &faces()[face];
    let Some(drawn) = source
        .font
        .outline_glyphs()
        .get(harfrust::GlyphId::new(u32::from(glyph)))
    else {
        return;
    };
    let mut sink = PdfPath {
        out: String::new(),
        origin,
        scale: source.scale * FONT_SIZE / 1000.0,
        last: (0.0, 0.0),
    };
    if drawn
        .draw(&DrawOptions::new(), DrawMemory::Scratch, &mut sink)
        .is_ok()
        && !sink.out.is_empty()
    {
        paths.push_str(&sink.out);
        paths.push_str("f\n");
    }
}

struct PdfPath {
    out: String,
    origin: (f32, f32),
    scale: f32,
    last: (f32, f32),
}

impl PdfPath {
    fn point(&self, x: f32, y: f32) -> String {
        format!(
            "{} {}",
            real((self.origin.0 + x * self.scale).into()),
            real((self.origin.1 + y * self.scale).into())
        )
    }
}

impl PathSink for PdfPath {
    fn move_to(&mut self, x: f32, y: f32) {
        let _ = writeln!(self.out, "{} m", self.point(x, y));
        self.last = (x, y);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        let _ = writeln!(self.out, "{} l", self.point(x, y));
        self.last = (x, y);
    }

    fn quad_to(&mut self, cx0: f32, cy0: f32, x: f32, y: f32) {
        let (x0, y0) = self.last;
        self.curve_to(
            x0 + 2.0 / 3.0 * (cx0 - x0),
            y0 + 2.0 / 3.0 * (cy0 - y0),
            x + 2.0 / 3.0 * (cx0 - x),
            y + 2.0 / 3.0 * (cy0 - y),
            x,
            y,
        );
    }

    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        let _ = writeln!(
            self.out,
            "{} {} {} c",
            self.point(cx0, cy0),
            self.point(cx1, cy1),
            self.point(x, y)
        );
        self.last = (x, y);
    }

    fn close(&mut self) {
        self.out.push_str("h\n");
    }
}

fn line(content: &mut String, x1: f32, y1: f32, x2: f32, y2: f32) {
    let _ = writeln!(
        content,
        "{} {} m {} {} l S",
        real(x1.into()),
        real(y1.into()),
        real(x2.into()),
        real(y2.into())
    );
}

fn utf16_hex(text: &str) -> String {
    text.encode_utf16()
        .map(|unit| format!("{unit:04X}"))
        .collect()
}

pub(crate) fn to_unicode(cids: &[(u16, String)]) -> String {
    let mut cmap = String::from(
        "/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n\
         /CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\n\
         /CMapName /Adobe-Identity-UCS def\n/CMapType 2 def\n\
         1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n",
    );
    let entries: Vec<(usize, &str)> = cids
        .iter()
        .enumerate()
        .map(|(code, (_, text))| (code, text.as_str()))
        .collect();
    for chunk in entries.chunks(100) {
        let _ = writeln!(cmap, "{} beginbfchar", chunk.len());
        for (code, text) in chunk {
            let _ = writeln!(cmap, "<{code:04X}> <{}>", utf16_hex(text));
        }
        cmap.push_str("endbfchar\n");
    }
    cmap.push_str("endcmap\nCMapName currentdict /CMap defineresource pop\nend\nend\n");
    cmap
}

pub(crate) fn subset_tag(face: usize, gids: &[u16]) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in std::iter::once(face as u8).chain(gids.iter().flat_map(|gid| gid.to_be_bytes())) {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    (0..6)
        .map(|_| {
            let letter = char::from(b'A' + (hash % 26) as u8);
            hash /= 26;
            letter
        })
        .collect()
}
