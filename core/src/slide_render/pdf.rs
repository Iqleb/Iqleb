use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::{self, Write};

use subsetter::GlyphRemapper;

use super::fonts::{faces, FACE_COUNT};
use super::scene::{
    HatchOp, ImageOp, Matrix, Op, PathOp, Scene, Segment, ShadingGeometry, ShadingOp, TextOp,
    TiledOp,
};
use super::{output_error, RenderError};
use crate::cancel::ConversionCancellation;
use crate::image_pdf::writer::{real, Filter, ObjectId, PdfWriter};
use crate::rich_content::{MediaId, RgbColor};
use crate::table_pdf::emit::{subset_tag, to_unicode};

struct Used {
    object: ObjectId,
    remapper: GlyphRemapper,
    codes: BTreeMap<(u16, String), u16>,
    cids: Vec<(u16, String)>,
}

const INLINE_TARGET_BYTES: usize = 256;

#[derive(Default)]
struct Actions<'a> {
    by_address: BTreeMap<*const u8, ObjectId>,
    by_target: BTreeMap<&'a str, ObjectId>,
}

struct Writer<'a, W: Write> {
    pdf: PdfWriter<W>,
    actions: Actions<'a>,
    used: [Option<Used>; FACE_COUNT],
    images: BTreeMap<MediaId, (usize, ObjectId)>,
    shadings: Vec<ObjectId>,
    patterns: Vec<ObjectId>,
}

pub(super) fn write<W: Write>(
    scene: &Scene,
    out: W,
    cancellation: &ConversionCancellation,
    progress: &mut dyn FnMut(usize),
) -> Result<W, RenderError> {
    let mut writer = Writer {
        pdf: PdfWriter::new(out).map_err(output_error)?,
        actions: Actions::default(),
        used: Default::default(),
        images: BTreeMap::new(),
        shadings: Vec::new(),
        patterns: Vec::new(),
    };
    let pages = writer.pdf.reserve();
    let resources = writer.pdf.reserve();
    let mut kids = Vec::new();
    for page in &scene.pages {
        if cancellation.is_cancelled() {
            return Err(RenderError::Cancelled);
        }
        let mut content = String::new();
        let mut links = Vec::new();
        for op in &page.ops {
            match op {
                Op::Path(path) => path_op(&mut content, path, page.height),
                Op::Shading(shading) => writer.shading(&mut content, shading, page.height)?,
                Op::Hatch(hatch) => hatch_op(&mut content, hatch, page.height),
                Op::Image(image) => {
                    writer.image(scene, &mut content, image, page.height, cancellation)?
                }
                Op::Tiled(tiled) => {
                    writer.tiled(scene, &mut content, tiled, page.height, cancellation)?
                }
                Op::Text(text) => {
                    writer.text(&mut content, text, page.height);
                    if let Some(target) = &text.link {
                        links.push(writer.link(text, target, page.height)?);
                    }
                }
            }
        }
        let annots = if links.is_empty() {
            String::new()
        } else {
            let ids: Vec<String> = links.iter().map(ToString::to_string).collect();
            format!(" /Annots [{}]", ids.join(" "))
        };
        let stream = writer.pdf.reserve();
        writer
            .pdf
            .stream(stream, "", Filter::Flate, |out| {
                out.write_all(content.as_bytes())
            })
            .map_err(output_error)?;
        let object = writer.pdf.reserve();
        writer
            .pdf
            .object(
                object,
                &format!(
                    "<< /Type /Page /Parent {pages} /MediaBox [0 0 {} {}] /Resources {resources} /Contents {stream}{annots} >>",
                    real(page.width.into()),
                    real(page.height.into())
                ),
            )
            .map_err(output_error)?;
        kids.push(object);
        progress(kids.len());
    }
    let mut fonts = String::new();
    for face in 0..FACE_COUNT {
        let Some(used) = writer.used[face].take() else {
            continue;
        };
        if cancellation.is_cancelled() {
            return Err(RenderError::Cancelled);
        }
        let _ = write!(fonts, " /F{face} {}", used.object);
        writer.font(face, used)?;
    }
    let images: String = writer
        .images
        .values()
        .map(|(index, id)| format!(" /Im{index} {id}"))
        .collect();
    let shadings: String = writer
        .shadings
        .iter()
        .enumerate()
        .map(|(index, id)| format!(" /Sh{index} {id}"))
        .collect();
    let patterns: String = writer
        .patterns
        .iter()
        .enumerate()
        .map(|(index, id)| format!(" /P{index} {id}"))
        .collect();
    let io = |result: io::Result<()>| result.map_err(output_error);
    io(writer.pdf.object(
        resources,
        &format!(
            "<< /Font <<{fonts} >> /XObject <<{images} >> /Shading <<{shadings} >> /Pattern <<{patterns} >> >>"
        ),
    ))?;
    let kids: Vec<String> = kids.iter().map(ToString::to_string).collect();
    io(writer.pdf.object(
        pages,
        &format!(
            "<< /Type /Pages /Kids [{}] /Count {} >>",
            kids.join(" "),
            kids.len()
        ),
    ))?;
    let catalog = writer.pdf.reserve();
    io(writer
        .pdf
        .object(catalog, &format!("<< /Type /Catalog /Pages {pages} >>")))?;
    let info = writer.info(scene)?;
    writer
        .pdf
        .finish_with_info(catalog, info)
        .map_err(output_error)
}

pub(crate) fn text_string(value: &str) -> String {
    let units: String = value
        .encode_utf16()
        .map(|unit| format!("{unit:04X}"))
        .collect();
    format!("<FEFF{units}>")
}

fn uri_string(target: &str) -> String {
    let mut out = String::new();
    for byte in target.bytes() {
        match byte {
            b'(' | b')' | b'\\' => {
                out.push('\\');
                out.push(char::from(byte));
            }
            0x21..=0x7E => out.push(char::from(byte)),
            _ => {
                let _ = write!(out, "%{byte:02X}");
            }
        }
    }
    out
}

fn uri_action(target: &str) -> String {
    format!("<< /S /URI /URI ({}) >>", uri_string(target))
}

fn colour(c: RgbColor) -> String {
    format!(
        "{} {} {}",
        real(f64::from(c.red) / 255.0),
        real(f64::from(c.green) / 255.0),
        real(f64::from(c.blue) / 255.0)
    )
}

fn point(x: f32, y: f32, height: f32) -> String {
    format!("{} {}", real(x.into()), real((height - y).into()))
}

fn segments(content: &mut String, segments: &[Segment], height: f32) {
    for segment in segments {
        let _ = match *segment {
            Segment::Move(x, y) => writeln!(content, "{} m", point(x, y, height)),
            Segment::Line(x, y) => writeln!(content, "{} l", point(x, y, height)),
            Segment::Cubic(x1, y1, x2, y2, x, y) => writeln!(
                content,
                "{} {} {} c",
                point(x1, y1, height),
                point(x2, y2, height),
                point(x, y, height)
            ),
            Segment::Close => writeln!(content, "h"),
        };
    }
}

fn hatch_op(content: &mut String, hatch: &HatchOp, height: f32) {
    content.push_str("q\n");
    segments(content, &hatch.clip, height);
    let _ = writeln!(content, "W n");
    let _ = writeln!(
        content,
        "{} RG {} w",
        colour(hatch.color),
        real(hatch.width.into())
    );
    segments(content, &hatch.lines, height);
    content.push_str("S\nQ\n");
}

fn path_op(content: &mut String, path: &PathOp, height: f32) {
    content.push_str("q\n");
    if let Some(fill) = path.fill {
        let _ = writeln!(content, "{} rg", colour(fill));
    }
    if let Some(stroke) = path.stroke {
        let _ = writeln!(
            content,
            "{} RG {} w",
            colour(stroke.color),
            real(stroke.width.into())
        );
    }
    segments(content, &path.segments, height);
    content.push_str(match (path.fill.is_some(), path.stroke.is_some()) {
        (true, true) => "B\n",
        (true, false) => "f\n",
        _ => "S\n",
    });
    content.push_str("Q\n");
}

fn stitching(stops: &[(f32, RgbColor)]) -> String {
    let mut functions = Vec::new();
    let mut bounds = Vec::new();
    let mut cursor = 0.0f32;
    let mut current = stops[0].1;
    let mut piece = |from: RgbColor, to: RgbColor, end: f32| {
        functions.push(format!(
            "<< /FunctionType 2 /Domain [0 1] /C0 [{}] /C1 [{}] /N 1 >>",
            colour(from),
            colour(to)
        ));
        bounds.push(real(end.into()));
    };
    for &(position, color) in stops {
        if position > cursor {
            piece(current, color, position);
            cursor = position;
        }
        current = color;
    }
    if cursor < 1.0 {
        piece(current, current, 1.0);
    }
    bounds.pop();
    let encode = functions
        .iter()
        .map(|_| "0 1")
        .collect::<Vec<_>>()
        .join(" ");
    format!(
        "<< /FunctionType 3 /Domain [0 1] /Functions [{}] /Bounds [{}] /Encode [{}] >>",
        functions.join(" "),
        bounds.join(" "),
        encode
    )
}

fn glyph_matrix(matrix: &Matrix, x: f32, y: f32, height: f32) -> String {
    let (px, py) = matrix.apply((x, y));
    format!(
        "{} {} {} {} {} {}",
        real(matrix.a.into()),
        real((-matrix.b).into()),
        real((-matrix.c).into()),
        real(matrix.d.into()),
        real(px.into()),
        real((height - py).into())
    )
}

impl<'a, W: Write> Writer<'a, W> {
    fn text(&mut self, content: &mut String, text: &TextOp, height: f32) {
        let _ = writeln!(content, "q\n{} rg\nBT", colour(text.color));
        let _ = writeln!(content, "/F{} {} Tf", text.face, real(text.size.into()));
        if text.rtl {
            content.push_str("/ReversedChars BMC\n");
        }
        let mut outlines = String::new();
        let source = &faces()[text.face];
        let scale = text.size / source.units_per_em;
        for glyph in &text.glyphs {
            let Some((from, to)) = glyph.text else {
                let drawn: Vec<Segment> = source
                    .outline(glyph.id)
                    .into_iter()
                    .map(|segment| {
                        segment
                            .transformed(&Matrix {
                                a: scale,
                                b: 0.0,
                                c: 0.0,
                                d: -scale,
                                e: glyph.x,
                                f: glyph.y,
                            })
                            .transformed(&text.matrix)
                    })
                    .collect();
                if !drawn.is_empty() {
                    segments(&mut outlines, &drawn, height);
                    outlines.push_str("f\n");
                }
                continue;
            };
            let code = self.code(text.face, glyph.id, &text.source[from..to]);
            let _ = writeln!(
                content,
                "{} Tm <{code:04X}> Tj",
                glyph_matrix(&text.matrix, glyph.x, glyph.y, height)
            );
        }
        if text.rtl {
            content.push_str("EMC\n");
        }
        content.push_str("ET\n");
        content.push_str(&outlines);
        content.push_str("Q\n");
    }

    fn action(&mut self, target: &'a str) -> Result<String, RenderError> {
        if target.len() <= INLINE_TARGET_BYTES {
            return Ok(uri_action(target));
        }
        if let Some(id) = self.actions.by_address.get(&target.as_ptr()) {
            return Ok(id.to_string());
        }
        let id = match self.actions.by_target.get(target) {
            Some(&id) => id,
            None => {
                let id = self.pdf.reserve();
                self.pdf
                    .object(id, &uri_action(target))
                    .map_err(output_error)?;
                self.actions.by_target.insert(target, id);
                id
            }
        };
        self.actions.by_address.insert(target.as_ptr(), id);
        Ok(id.to_string())
    }

    fn link(
        &mut self,
        text: &TextOp,
        target: &'a str,
        height: f32,
    ) -> Result<ObjectId, RenderError> {
        let action = self.action(target)?;
        let face = &faces()[text.face];
        let up = face.ascent * text.size / 1000.0;
        let down = face.descent * text.size / 1000.0;
        let corners = [
            (0.0, -up),
            (text.width, -up),
            (0.0, -down),
            (text.width, -down),
        ]
        .map(|corner| text.matrix.apply(corner));
        let low = |pick: fn((f32, f32)) -> f32| {
            corners.iter().copied().map(pick).fold(f32::MAX, f32::min)
        };
        let high = |pick: fn((f32, f32)) -> f32| {
            corners.iter().copied().map(pick).fold(f32::MIN, f32::max)
        };
        let id = self.pdf.reserve();
        self.pdf
            .object(
                id,
                &format!(
                    "<< /Type /Annot /Subtype /Link /Rect [{} {} {} {}] /Border [0 0 0] \
                     /A {action} >>",
                    real(low(|c| c.0).into()),
                    real((height - high(|c| c.1)).into()),
                    real(high(|c| c.0).into()),
                    real((height - low(|c| c.1)).into())
                ),
            )
            .map_err(output_error)?;
        Ok(id)
    }

    fn info(&mut self, scene: &Scene) -> Result<Option<ObjectId>, RenderError> {
        let entries: Vec<String> = [("Title", &scene.info.title), ("Author", &scene.info.author)]
            .into_iter()
            .filter_map(|(key, value)| {
                value
                    .as_deref()
                    .filter(|value| !value.is_empty())
                    .map(|value| format!("/{key} {}", text_string(value)))
            })
            .collect();
        if entries.is_empty() {
            return Ok(None);
        }
        let id = self.pdf.reserve();
        self.pdf
            .object(id, &format!("<< {} >>", entries.join(" ")))
            .map_err(output_error)?;
        Ok(Some(id))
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

    fn shading(
        &mut self,
        content: &mut String,
        shading: &ShadingOp,
        height: f32,
    ) -> Result<(), RenderError> {
        let coordinates = match shading.geometry {
            ShadingGeometry::Axial { from, to } => format!(
                "/ShadingType 2 /Coords [{} {}]",
                point(from.0, from.1, height),
                point(to.0, to.1, height)
            ),
            ShadingGeometry::Radial { center, radius } => format!(
                "/ShadingType 3 /Coords [{} 0 {} 0 {}]",
                point(center.0, center.1, height),
                point(center.0, center.1, height),
                real(radius.into())
            ),
        };
        let id = self.pdf.reserve();
        self.pdf
            .object(
                id,
                &format!(
                    "<< {coordinates} /ColorSpace /DeviceRGB /Function {} /Extend [true true] >>",
                    stitching(&shading.stops)
                ),
            )
            .map_err(output_error)?;
        let index = self.shadings.len();
        self.shadings.push(id);
        content.push_str("q\n");
        segments(content, &shading.segments, height);
        let _ = writeln!(content, "W n\n/Sh{index} sh\nQ");
        Ok(())
    }

    fn image(
        &mut self,
        scene: &Scene,
        content: &mut String,
        image: &ImageOp,
        height: f32,
        cancellation: &ConversionCancellation,
    ) -> Result<(), RenderError> {
        let (index, _) = self.image_object(scene, &image.media, cancellation)?;
        let m = image.matrix;
        content.push_str("q\n");
        if let Some(outline) = &image.outline {
            segments(content, outline, height);
            content.push_str("W n\n");
        } else if let Some(clip) = image.clip {
            let corners = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)].map(|corner| {
                let (x, y) = clip.apply(corner);
                format!("{} {}", real(x.into()), real((height - y).into()))
            });
            let _ = writeln!(
                content,
                "{} m {} l {} l {} l h W n",
                corners[0], corners[1], corners[2], corners[3]
            );
        }
        let _ = writeln!(
            content,
            "{} {} {} {} {} {} cm\n/Im{index} Do\nQ",
            real(m.a.into()),
            real((-m.b).into()),
            real((-m.c).into()),
            real(m.d.into()),
            real((m.c + m.e).into()),
            real((height - m.d - m.f).into())
        );
        Ok(())
    }

    fn image_object(
        &mut self,
        scene: &Scene,
        media: &MediaId,
        cancellation: &ConversionCancellation,
    ) -> Result<(usize, ObjectId), RenderError> {
        if let Some(&entry) = self.images.get(media) {
            return Ok(entry);
        }
        let object = self.picture(scene, media, cancellation)?;
        let entry = (self.images.len(), object);
        self.images.insert(media.clone(), entry);
        Ok(entry)
    }

    fn tiled(
        &mut self,
        scene: &Scene,
        content: &mut String,
        tiled: &TiledOp,
        height: f32,
        cancellation: &ConversionCancellation,
    ) -> Result<(), RenderError> {
        let (index, image) = self.image_object(scene, &tiled.media, cancellation)?;
        let m = tiled.matrix;
        let pattern = self.pdf.reserve();
        self.pdf
            .stream(
                pattern,
                &format!(
                    "/Type /Pattern /PatternType 1 /PaintType 1 /TilingType 1 /BBox [0 0 1 1] /XStep 1 /YStep 1 \
                     /Matrix [{} {} {} {} {} {}] /Resources << /XObject << /Im{index} {image} >> >>",
                    real(m.a.into()),
                    real((-m.b).into()),
                    real((-m.c).into()),
                    real(m.d.into()),
                    real((m.c + m.e).into()),
                    real((height - m.d - m.f).into())
                ),
                Filter::Flate,
                |out| writeln!(out, "/Im{index} Do"),
            )
            .map_err(output_error)?;
        let slot = self.patterns.len();
        self.patterns.push(pattern);
        let _ = writeln!(content, "q\n/Pattern cs\n/P{slot} scn");
        segments(content, &tiled.outline, height);
        content.push_str("f\nQ\n");
        Ok(())
    }

    fn picture(
        &mut self,
        scene: &Scene,
        media: &MediaId,
        cancellation: &ConversionCancellation,
    ) -> Result<ObjectId, RenderError> {
        if cancellation.is_cancelled() {
            return Err(RenderError::Cancelled);
        }
        let embedded = scene
            .media
            .get(media)
            .ok_or_else(|| RenderError::Picture(format!("{} is missing", media.0)))?;
        let decoded = iqleb_image::decode_from_memory(&embedded.bytes)
            .map_err(|error| RenderError::Picture(error.to_string()))?;
        let (width, height, rgba) = decoded.to_rgba8();
        let translucent = rgba
            .as_chunks::<4>()
            .0
            .iter()
            .any(|pixel| pixel[3] < u8::MAX);
        let mask = if translucent {
            let id = self.pdf.reserve();
            self.pdf
                .stream(
                    id,
                    &format!(
                        "/Type /XObject /Subtype /Image /Width {width} /Height {height} /ColorSpace /DeviceGray /BitsPerComponent 8"
                    ),
                    Filter::Flate,
                    |out| {
                        let alpha: Vec<u8> = rgba
                            .as_chunks::<4>()
                            .0
                            .iter()
                            .map(|pixel| pixel[3])
                            .collect();
                        out.write_all(&alpha)
                    },
                )
                .map_err(output_error)?;
            format!(" /SMask {id}")
        } else {
            String::new()
        };
        let id = self.pdf.reserve();
        self.pdf
            .stream(
                id,
                &format!(
                    "/Type /XObject /Subtype /Image /Width {width} /Height {height} /ColorSpace /DeviceRGB /BitsPerComponent 8{mask}"
                ),
                Filter::Flate,
                |out| {
                    for chunk in rgba.chunks(65_536 * 4) {
                        let rgb: Vec<u8> = chunk
                            .as_chunks::<4>()
                            .0
                            .iter()
                            .flat_map(|pixel| [pixel[0], pixel[1], pixel[2]])
                            .collect();
                        out.write_all(&rgb)?;
                    }
                    Ok(())
                },
            )
            .map_err(output_error)?;
        Ok(id)
    }

    fn font(&mut self, face: usize, used: Used) -> Result<(), RenderError> {
        let source = &faces()[face];
        let data = subsetter::subset(source.data, 0, &used.remapper)
            .map_err(|e| RenderError::Output(format!("{e:?}")))?;
        let gids: Vec<u16> = used.remapper.remapped_gids().collect();
        let base = format!("{}+{}", subset_tag(face, &gids), source.name);
        let italic = if source.name.contains("Italic") {
            -12
        } else {
            0
        };
        let io = |result: io::Result<()>| result.map_err(output_error);
        let file = self.pdf.reserve();
        io(self.pdf.stream(
            file,
            &format!("/Length1 {}", data.len()),
            Filter::Flate,
            |out| out.write_all(&data),
        ))?;
        let [x_min, y_min, x_max, y_max] = source.bounds.map(|value| value.round() as i64);
        let descriptor = self.pdf.reserve();
        io(self.pdf.object(
            descriptor,
            &format!(
                "<< /Type /FontDescriptor /FontName /{base} /Flags 4 /FontBBox [{x_min} {y_min} {x_max} {y_max}] \
                 /ItalicAngle {italic} /Ascent {} /Descent {} /CapHeight {} /StemV 80 /FontFile2 {file} >>",
                source.ascent.round() as i64,
                source.descent.round() as i64,
                source.ascent.round() as i64
            ),
        ))?;
        let widths: Vec<String> = used
            .cids
            .iter()
            .map(|(gid, _)| (source.advance(gids[usize::from(*gid)]).round() as i64).to_string())
            .collect();
        let map = self.pdf.reserve();
        io(self.pdf.stream(map, "", Filter::Flate, |out| {
            used.cids
                .iter()
                .try_for_each(|(gid, _)| out.write_all(&gid.to_be_bytes()))
        }))?;
        let cid = self.pdf.reserve();
        io(self.pdf.object(
            cid,
            &format!(
                "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /{base} \
                 /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> \
                 /FontDescriptor {descriptor} /W [0 [{}]] /CIDToGIDMap {map} >>",
                widths.join(" ")
            ),
        ))?;
        let cmap = self.pdf.reserve();
        io(self.pdf.stream(cmap, "", Filter::Flate, |out| {
            out.write_all(to_unicode(&used.cids).as_bytes())
        }))?;
        io(self.pdf.object(
            used.object,
            &format!(
                "<< /Type /Font /Subtype /Type0 /BaseFont /{base} /Encoding /Identity-H \
                 /DescendantFonts [{cid}] /ToUnicode {cmap} >>"
            ),
        ))
    }
}
