use crate::InputFormat;
use quick_xml::{events::Event, Reader};
use std::io::Read;
use std::path::Path;

pub fn inspect_writer(path: &Path, format: InputFormat) -> Option<&'static str> {
    let (part, field) = match format {
        InputFormat::Xlsx | InputFormat::Xlsb | InputFormat::Docx | InputFormat::Pptx => {
            ("docProps/app.xml", "Application")
        }
        InputFormat::Ods | InputFormat::Odt | InputFormat::Odp => ("meta.xml", "generator"),
        _ => return None,
    };
    let mut archive = zip::ZipArchive::new(std::fs::File::open(path).ok()?).ok()?;
    let mut bytes = Vec::new();
    const LIMIT: u64 = 65536;
    archive
        .by_name(part)
        .ok()?
        .take(LIMIT + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 > LIMIT {
        return None;
    }
    let mut reader = Reader::from_reader(bytes.as_slice());
    loop {
        match reader.read_event().ok()? {
            Event::Start(tag) if tag.local_name().as_ref() == field => {
                let Event::Text(text) = reader.read_event().ok()? else {
                    return None;
                };
                if !matches!(reader.read_event().ok()?, Event::End(_)) {
                    return None;
                }
                return match text.as_ref() {
                    "Iqleb" => Some("Iqleb"),
                    "Microsoft Excel" => Some("Microsoft Excel"),
                    "Microsoft Word" => Some("Microsoft Word"),
                    "Microsoft PowerPoint" => Some("Microsoft PowerPoint"),
                    "LibreOffice" => Some("LibreOffice"),
                    _ => None,
                };
            }
            Event::Eof => return None,
            _ => {}
        }
    }
}
