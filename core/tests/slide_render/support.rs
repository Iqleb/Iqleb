use std::collections::BTreeMap;
use std::io::{Cursor, Read};

use iqleb_core::rich_content::{
    AutoFit, Bullet, CanvasRect, CanvasSize, EmbeddedMedia, Image, ListItem, MediaId,
    ObjectContent, ObjectDetail, ObjectFrame, Paragraph, ParagraphAlignment, ParagraphStyle,
    PathCommand, PathPoint, Presentation, PresetGeometry, RgbColor, Run, ShapeContent, ShapeFill,
    ShapeGeometry, ShapePath, ShapeStroke, Slide, SlideElement, SlideObject, SlideParagraph,
    TextBody, TextDirection, TextStyle, UnsupportedKind, UnsupportedObject,
};
use iqleb_core::slide_render::{layout, Op, RenderLimits, Scene, TextOp};
use iqleb_core::ConversionCancellation;

pub(super) const EMU: i64 = 12_700;
pub(super) const SLIDE_WIDTH_PT: f32 = 720.0;
pub(super) const SLIDE_HEIGHT_PT: f32 = 405.0;
pub(super) const RED: [u8; 4] = [255, 0, 0, 255];
pub(super) const BLUE: [u8; 4] = [0, 0, 255, 255];
pub(super) const WHITE: [u8; 4] = [255, 255, 255, 255];

pub(super) fn emu(points: f32) -> i64 {
    (points * EMU as f32).round() as i64
}

pub(super) fn bounds(x: f32, y: f32, w: f32, h: f32) -> CanvasRect {
    CanvasRect {
        x_emu: emu(x),
        y_emu: emu(y),
        width_emu: emu(w),
        height_emu: emu(h),
    }
}

pub(super) fn rgb(red: u8, green: u8, blue: u8) -> RgbColor {
    RgbColor { red, green, blue }
}

pub(super) fn run(text: &str) -> Run {
    Run {
        text: text.to_owned(),
        ..Run::default()
    }
}

pub(super) fn styled(text: &str, family: Option<&str>, size: f32, bold: bool, italic: bool) -> Run {
    Run {
        text: text.to_owned(),
        style: TextStyle {
            font_family: family.map(str::to_owned),
            font_size_half_points: Some((size * 2.0) as u16),
            bold,
            italic,
            ..TextStyle::default()
        },
        ..Run::default()
    }
}

pub(super) fn paragraph(runs: Vec<Run>) -> SlideParagraph {
    let details = vec![Default::default(); runs.len()];
    SlideParagraph {
        paragraph: Paragraph {
            runs,
            ..Paragraph::default()
        },
        run_details: details,
        ..SlideParagraph::default()
    }
}

pub(super) fn plain(text: &str) -> SlideParagraph {
    paragraph(vec![styled(text, Some("Calibri"), 18.0, false, false)])
}

pub(super) fn right_to_left(mut paragraph: SlideParagraph) -> SlideParagraph {
    paragraph.paragraph.style = ParagraphStyle {
        direction: TextDirection::RightToLeft,
        ..paragraph.paragraph.style
    };
    paragraph
}

pub(super) fn aligned(
    mut paragraph: SlideParagraph,
    alignment: ParagraphAlignment,
) -> SlideParagraph {
    paragraph.paragraph.style.alignment = alignment;
    paragraph
}

pub(super) fn bulleted(mut paragraph: SlideParagraph, marker: &str) -> SlideParagraph {
    paragraph.bullet = Bullet::Character(marker.to_owned());
    paragraph.paragraph.list = Some(ListItem {
        level: 0,
        number: None,
        marker: marker.to_owned(),
    });
    paragraph.margin_left_emu = Some(emu(27.0));
    paragraph.indent_emu = Some(-emu(27.0));
    paragraph
}

pub(super) fn object(frame: Option<CanvasRect>, content: ObjectContent) -> SlideElement {
    framed(
        ObjectFrame {
            bounds: frame,
            ..ObjectFrame::default()
        },
        content,
    )
}

pub(super) fn framed(frame: ObjectFrame, content: ObjectContent) -> SlideElement {
    SlideElement::Object(Box::new(SlideObject {
        id: None,
        name: None,
        frame,
        content,
        detail: ObjectDetail::default(),
    }))
}

pub(super) fn shape(
    geometry: ShapeGeometry,
    fill: ShapeFill,
    stroke: Option<ShapeStroke>,
    text: Option<TextBody>,
) -> ObjectContent {
    ObjectContent::Shape(ShapeContent {
        geometry,
        fill,
        stroke,
        text,
        placeholder: None,
    })
}

pub(super) fn rectangle(frame: CanvasRect, color: RgbColor) -> SlideElement {
    object(
        Some(frame),
        shape(
            ShapeGeometry::Preset(PresetGeometry::Rectangle),
            ShapeFill::Solid(color),
            None,
            None,
        ),
    )
}

pub(super) fn text_box(frame: CanvasRect, paragraphs: Vec<SlideParagraph>) -> SlideElement {
    text_box_with(frame, paragraphs, AutoFit::Unspecified)
}

pub(super) fn text_box_with(
    frame: CanvasRect,
    paragraphs: Vec<SlideParagraph>,
    autofit: AutoFit,
) -> SlideElement {
    object(
        Some(frame),
        shape(
            ShapeGeometry::Preset(PresetGeometry::Rectangle),
            ShapeFill::None,
            None,
            Some(TextBody {
                paragraphs,
                autofit,
                ..TextBody::default()
            }),
        ),
    )
}

pub(super) fn unsupported(frame: CanvasRect, kind: UnsupportedKind) -> SlideElement {
    object(
        Some(frame),
        ObjectContent::Unsupported(UnsupportedObject { kind, detail: None }),
    )
}

pub(super) fn stroke(color: RgbColor, width_pt: f32) -> ShapeStroke {
    ShapeStroke {
        color: Some(color),
        width_emu: Some(emu(width_pt)),
    }
}

pub(super) fn deck(slides: Vec<Vec<SlideElement>>) -> Presentation {
    Presentation {
        slide_size: Some(CanvasSize {
            width_emu: emu(SLIDE_WIDTH_PT),
            height_emu: emu(SLIDE_HEIGHT_PT),
        }),
        slides: slides
            .into_iter()
            .map(|elements| Slide {
                elements,
                ..Slide::default()
            })
            .collect(),
        ..Presentation::default()
    }
}

pub(super) fn one_slide(elements: Vec<SlideElement>) -> Presentation {
    deck(vec![elements])
}

pub(super) fn picture(
    presentation: &mut Presentation,
    name: &str,
    bytes: Vec<u8>,
    media_type: &str,
) -> Image {
    let id = MediaId(name.to_owned());
    presentation.media.insert(
        id.clone(),
        EmbeddedMedia {
            media_type: media_type.to_owned(),
            bytes,
        },
    );
    Image {
        media: id,
        alt_text: None,
        description: None,
        size: None,
        flip_horizontal: false,
        flip_vertical: false,
        rotation_degrees: 0,
    }
}

pub(super) fn png(width: u32, height: u32, pixel: impl Fn(u32, u32) -> [u8; 4]) -> Vec<u8> {
    let mut image = image::RgbaImage::new(width, height);
    for (x, y, out) in image.enumerate_pixels_mut() {
        *out = image::Rgba(pixel(x, y));
    }
    let mut bytes = Cursor::new(Vec::new());
    image
        .write_to(&mut bytes, image::ImageFormat::Png)
        .expect("encode a PNG");
    bytes.into_inner()
}

pub(super) fn two_tone() -> Vec<u8> {
    png(2, 1, |x, _| if x == 0 { RED } else { BLUE })
}

pub(super) fn point(x: i32, y: i32) -> PathPoint {
    PathPoint { x, y }
}

pub(super) fn triangle() -> ShapeGeometry {
    ShapeGeometry::Path(ShapePath {
        width: 100,
        height: 100,
        commands: vec![
            PathCommand::Move(point(0, 0)),
            PathCommand::Line(point(100, 0)),
            PathCommand::Line(point(0, 100)),
            PathCommand::Close,
        ],
    })
}

pub(super) fn pixel(presentation: &Presentation, x: usize, y: usize) -> [u8; 4] {
    let image = scene(presentation)
        .rasterise(0, 72.0, &ConversionCancellation::new())
        .expect("rasterises");
    let at = (y * image.width as usize + x) * 4;
    [
        image.rgba[at],
        image.rgba[at + 1],
        image.rgba[at + 2],
        image.rgba[at + 3],
    ]
}

pub(super) fn content_streams(bytes: &[u8]) -> String {
    let mut text = String::new();
    let mut rest = bytes;
    while let Some(start) = rest.windows(8).position(|window| window == b"\nstream\n") {
        let body = &rest[start + 8..];
        let end = body
            .windows(9)
            .position(|window| window == b"endstream")
            .unwrap_or(body.len());
        let mut inflated = Vec::new();
        if flate2::read::ZlibDecoder::new(&body[..end])
            .read_to_end(&mut inflated)
            .is_ok()
        {
            text.push_str(&String::from_utf8_lossy(&inflated));
        }
        rest = &body[end..];
    }
    text
}

pub(super) fn scene(presentation: &Presentation) -> Scene<'_> {
    layout(
        presentation,
        &RenderLimits::default(),
        &ConversionCancellation::new(),
    )
    .expect("the deck lays out")
}

pub(super) fn text_ops<'a>(scene: &'a Scene<'_>, page: usize) -> Vec<&'a TextOp> {
    scene.pages[page]
        .ops
        .iter()
        .filter_map(|op| match op {
            Op::Text(text) => Some(text),
            _ => None,
        })
        .collect()
}

pub(super) fn drawn_text(scene: &Scene, page: usize) -> String {
    text_ops(scene, page)
        .iter()
        .map(|op| op.source.as_str())
        .collect()
}

pub(super) fn pdf_bytes(scene: &Scene) -> Vec<u8> {
    scene
        .write_pdf(Vec::new(), &ConversionCancellation::new())
        .expect("the scene writes a PDF")
}

pub(super) fn counts(ops: &[Op]) -> BTreeMap<&'static str, usize> {
    let mut counts = BTreeMap::new();
    for op in ops {
        let key = match op {
            Op::Path(_) => "path",
            Op::Shading(_) => "shading",
            Op::Hatch(_) => "hatch",
            Op::Image(_) => "image",
            Op::Tiled(_) => "tiled",
            Op::Text(_) => "text",
        };
        *counts.entry(key).or_insert(0) += 1;
    }
    counts
}

pub(super) fn sha256_hex(bytes: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut state: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let mut padded = bytes.to_vec();
    padded.push(0x80);
    while padded.len() % 64 != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&((bytes.len() as u64) * 8).to_be_bytes());
    for block in padded.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for (index, word) in block.as_chunks::<4>().0.iter().enumerate() {
            w[index] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        }
        for index in 16..64 {
            let s0 = w[index - 15].rotate_right(7)
                ^ w[index - 15].rotate_right(18)
                ^ (w[index - 15] >> 3);
            let s1 = w[index - 2].rotate_right(17)
                ^ w[index - 2].rotate_right(19)
                ^ (w[index - 2] >> 10);
            w[index] = w[index - 16]
                .wrapping_add(s0)
                .wrapping_add(w[index - 7])
                .wrapping_add(s1);
        }
        let mut v = state;
        for index in 0..64 {
            let s1 = v[4].rotate_right(6) ^ v[4].rotate_right(11) ^ v[4].rotate_right(25);
            let choice = (v[4] & v[5]) ^ (!v[4] & v[6]);
            let t1 = v[7]
                .wrapping_add(s1)
                .wrapping_add(choice)
                .wrapping_add(K[index])
                .wrapping_add(w[index]);
            let s0 = v[0].rotate_right(2) ^ v[0].rotate_right(13) ^ v[0].rotate_right(22);
            let majority = (v[0] & v[1]) ^ (v[0] & v[2]) ^ (v[1] & v[2]);
            let t2 = s0.wrapping_add(majority);
            v = [
                t1.wrapping_add(t2),
                v[0],
                v[1],
                v[2],
                v[3].wrapping_add(t1),
                v[4],
                v[5],
                v[6],
            ];
        }
        for (slot, value) in state.iter_mut().zip(v) {
            *slot = slot.wrapping_add(value);
        }
    }
    state.iter().map(|word| format!("{word:08x}")).collect()
}
