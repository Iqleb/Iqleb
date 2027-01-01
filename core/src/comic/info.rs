use quick_xml::events::Event;
use quick_xml::Reader;

use crate::document_security::reference_text;

const MAX_FIELD_CHARS: usize = 1000;
const MAX_DEPTH: usize = 32;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ComicInfo {
    pub(crate) title: Option<String>,
    pub(crate) series: Option<String>,
    pub(crate) writer: Option<String>,
    pub(crate) right_to_left: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Field {
    Title,
    Series,
    Writer,
    Manga,
}

fn field(name: &str) -> Option<Field> {
    match name {
        "Title" => Some(Field::Title),
        "Series" => Some(Field::Series),
        "Writer" => Some(Field::Writer),
        "Manga" => Some(Field::Manga),
        _ => None,
    }
}

fn clean(text: &str) -> Option<String> {
    let text: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let text: String = text.trim().chars().take(MAX_FIELD_CHARS).collect();
    (!text.is_empty()).then_some(text)
}

pub(crate) fn parse(bytes: &[u8]) -> Option<ComicInfo> {
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    let source = std::str::from_utf8(bytes).ok()?;
    let mut reader = Reader::from_str(source);
    reader.config_mut().check_end_names = true;
    let mut info = ComicInfo::default();
    let mut depth = 0_usize;
    let mut saw_root = false;
    let mut open: Option<Field> = None;
    let mut text = String::new();
    loop {
        match reader.read_event().ok()? {
            Event::Start(element) => {
                depth += 1;
                if depth > MAX_DEPTH {
                    return None;
                }
                let name = element.local_name();
                if depth == 1 {
                    if name.as_ref() != "ComicInfo" {
                        return None;
                    }
                    saw_root = true;
                } else if depth == 2 {
                    open = field(name.as_ref());
                    text.clear();
                }
            }
            Event::Text(content) if open.is_some() => text.push_str(&content),
            Event::GeneralRef(reference) if open.is_some() => {
                let name: &str = reference.as_ref();
                text.push_str(&reference_text(name).unwrap_or_default());
            }
            Event::Empty(element) if depth == 0 => {
                if element.local_name().as_ref() != "ComicInfo" {
                    return None;
                }
                saw_root = true;
            }
            Event::End(_) => {
                if depth == 2 {
                    if let Some(open) = open.take() {
                        let value = clean(&text);
                        match open {
                            Field::Title => info.title = value,
                            Field::Series => info.series = value,
                            Field::Writer => info.writer = value,
                            Field::Manga => {
                                info.right_to_left = value
                                    .is_some_and(|v| v.eq_ignore_ascii_case("YesAndRightToLeft"));
                            }
                        }
                    }
                }
                depth = depth.checked_sub(1)?;
            }
            Event::Eof => break,
            _ => {}
        }
    }
    (saw_root && depth == 0).then_some(info)
}
