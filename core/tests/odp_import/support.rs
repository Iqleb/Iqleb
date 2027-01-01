pub(super) use crate::common::rich::PNG;
use iqleb_core::rich_content::{
    read_odp, ObjectContent, OdpReadError, Presentation, ShapeFill, SlideElement, SlideObject,
    SlideParagraph,
};
use iqleb_core::slide_render::{layout, RenderLimits, Scene};
use std::io::Write;
use std::path::{Path, PathBuf};
use tempfile::TempDir;

pub(super) const GIF: &[u8] = b"GIF89a\x01\x00\x01\x00\x00\x00\x00;";

pub(super) const MIMETYPE: &str = "application/vnd.oasis.opendocument.presentation";

pub(super) const NAMESPACES: &str =
    "xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" \
xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\" \
xmlns:table=\"urn:oasis:names:tc:opendocument:xmlns:table:1.0\" \
xmlns:draw=\"urn:oasis:names:tc:opendocument:xmlns:drawing:1.0\" \
xmlns:presentation=\"urn:oasis:names:tc:opendocument:xmlns:presentation:1.0\" \
xmlns:style=\"urn:oasis:names:tc:opendocument:xmlns:style:1.0\" \
xmlns:fo=\"urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0\" \
xmlns:svg=\"urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0\" \
xmlns:meta=\"urn:oasis:names:tc:opendocument:xmlns:meta:1.0\" \
xmlns:script=\"urn:oasis:names:tc:opendocument:xmlns:script:1.0\" \
xmlns:anim=\"urn:oasis:names:tc:opendocument:xmlns:animation:1.0\" \
xmlns:smil=\"urn:oasis:names:tc:opendocument:xmlns:smil-compatible:1.0\" \
xmlns:dc=\"http://purl.org/dc/elements/1.1/\" \
xmlns:xlink=\"http://www.w3.org/1999/xlink\"";

pub(super) const LAYOUT: &str = "<style:page-layout style:name=\"PM1\"><style:page-layout-properties fo:page-width=\"28cm\" fo:page-height=\"15.75cm\"/></style:page-layout>";
pub(super) const MASTER: &str =
    "<style:master-page style:name=\"Default\" style:page-layout-name=\"PM1\"/>";

pub(super) fn content(automatic: &str, pages: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<office:document-content {NAMESPACES} office:version=\"1.3\"><office:automatic-styles>{automatic}</office:automatic-styles><office:body><office:presentation>{pages}</office:presentation></office:body></office:document-content>"
    )
}

pub(super) fn styles(named: &str, automatic: &str, masters: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<office:document-styles {NAMESPACES} office:version=\"1.3\"><office:styles>{named}</office:styles><office:automatic-styles>{LAYOUT}{automatic}</office:automatic-styles><office:master-styles>{masters}</office:master-styles></office:document-styles>"
    )
}

pub(super) fn page(name: &str, shapes: &str) -> String {
    format!(
        "<draw:page draw:name=\"{name}\" draw:master-page-name=\"Default\">{shapes}</draw:page>"
    )
}

pub(super) fn text_box(x: &str, y: &str, w: &str, h: &str, paragraphs: &str) -> String {
    format!(
        "<draw:frame svg:x=\"{x}\" svg:y=\"{y}\" svg:width=\"{w}\" svg:height=\"{h}\"><draw:text-box>{paragraphs}</draw:text-box></draw:frame>"
    )
}

pub(super) struct Odp {
    pub(super) mimetype: String,
    pub(super) content: String,
    pub(super) styles: Option<String>,
    pub(super) meta: Option<String>,
    pub(super) manifest: Option<String>,
    pub(super) extra: Vec<(String, Vec<u8>)>,
}

impl Odp {
    pub(super) fn new(automatic: &str, pages: &str) -> Self {
        Self {
            mimetype: MIMETYPE.to_owned(),
            content: content(automatic, pages),
            styles: Some(styles("", "", MASTER)),
            meta: None,
            manifest: None,
            extra: Vec::new(),
        }
    }

    pub(super) fn slides(pages: &str) -> Self {
        Self::new("", pages)
    }

    pub(super) fn with_styles(mut self, styles: String) -> Self {
        self.styles = Some(styles);
        self
    }

    pub(super) fn with_extra(mut self, name: &str, bytes: impl Into<Vec<u8>>) -> Self {
        self.extra.push((name.to_owned(), bytes.into()));
        self
    }

    pub(super) fn bytes(&self) -> Vec<u8> {
        let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        let stored = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        let deflated = zip::write::SimpleFileOptions::default();
        writer.start_file("mimetype", stored).expect("mimetype");
        writer.write_all(self.mimetype.as_bytes()).expect("write");
        let mut put = |name: &str, bytes: &[u8]| {
            writer.start_file(name, deflated).expect("start entry");
            writer.write_all(bytes).expect("write entry");
        };
        put("content.xml", self.content.as_bytes());
        for (name, part) in [
            ("styles.xml", &self.styles),
            ("meta.xml", &self.meta),
            ("META-INF/manifest.xml", &self.manifest),
        ] {
            if let Some(part) = part {
                put(name, part.as_bytes());
            }
        }
        for (name, bytes) in &self.extra {
            put(name, bytes);
        }
        writer.finish().expect("finish").into_inner()
    }

    pub(super) fn write(&self, dir: &Path) -> PathBuf {
        let path = dir.join("deck.odp");
        std::fs::write(&path, self.bytes()).expect("write odp");
        path
    }

    pub(super) fn read(&self) -> Result<Presentation, OdpReadError> {
        let dir = TempDir::new().expect("tempdir");
        read_odp(&self.write(dir.path())).map(|report| report.presentation)
    }
}

pub(super) fn read_pages(pages: &str) -> Presentation {
    Odp::slides(pages).read().expect("read odp")
}

pub(super) fn read_with(automatic: &str, pages: &str) -> Presentation {
    Odp::new(automatic, pages).read().expect("read odp")
}

pub(super) fn refusal(odp: &Odp) -> (&'static str, String) {
    match odp.read().expect_err("the deck must be refused") {
        OdpReadError::Refused {
            code,
            stage,
            message,
            ..
        } => (code, format!("{stage}: {message}")),
        other => panic!("unexpected error {other}"),
    }
}

pub(super) fn objects(presentation: &Presentation, slide: usize) -> Vec<&SlideObject> {
    presentation.slides[slide]
        .elements
        .iter()
        .filter_map(|element| match element {
            SlideElement::Object(object) => Some(object.as_ref()),
            _ => None,
        })
        .collect()
}

pub(super) fn shape_text(object: &SlideObject) -> Vec<&SlideParagraph> {
    match &object.content {
        ObjectContent::Shape(shape) => shape
            .text
            .iter()
            .flat_map(|body| body.paragraphs.iter())
            .collect(),
        other => panic!("not a shape: {other:?}"),
    }
}

pub(super) fn text_of(paragraph: &SlideParagraph) -> String {
    paragraph
        .paragraph
        .runs
        .iter()
        .map(|run| run.text.as_str())
        .collect()
}

pub(super) fn fill_of(presentation: &Presentation) -> ShapeFill {
    match &objects(presentation, 0)[0].content {
        ObjectContent::Shape(shape) => shape.fill.clone(),
        other => panic!("not a shape: {other:?}"),
    }
}

pub(super) fn scene_of(presentation: &Presentation) -> Scene<'_> {
    layout(
        presentation,
        &RenderLimits::default(),
        &iqleb_core::ConversionCancellation::new(),
    )
    .expect("lays out")
}

pub(super) fn real_png() -> Vec<u8> {
    let mut bytes = std::io::Cursor::new(Vec::new());
    image::RgbaImage::from_pixel(1, 1, image::Rgba([200, 30, 60, 255]))
        .write_to(&mut bytes, image::ImageFormat::Png)
        .expect("encode a PNG");
    bytes.into_inner()
}

pub(super) fn constructs(presentation: &Presentation) -> Vec<&str> {
    presentation
        .diagnostics
        .iter()
        .map(|diagnostic| diagnostic.construct.as_str())
        .collect()
}
