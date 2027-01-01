use super::super::{u16_at, u32_at, Stream, BOF, EOF};
use super::walk::{
    biff8_after, body, header, opening, put, Header, Opening, SKIPPED, SUBSTREAM_BOF,
};

const NAME: u16 = 0x0018;
const BOUND_SHEET: u16 = 0x0085;
const CODEPAGE: u16 = 0x0042;
const DATEMODE: u16 = 0x0022;
const EXTERN_SHEET: u16 = 0x0017;
const FIXED: usize = 14;
const BOUND_SHEET_FIXED: usize = 6;
const WORD: usize = 2;

pub(super) struct Globals {
    pub sheets: Vec<u64>,
    pub end: u64,
    pub alternate_ids: bool,
    pub edits: Vec<(u64, u8)>,
}

enum Shape {
    Parsable,
    Skipped,
    Unusable,
}

fn shape(name: &[u8], biff5: bool) -> Shape {
    let characters = usize::from(name[3]);
    let declared = usize::from(u16_at(name, 4).unwrap_or(0));
    let text = if biff5 {
        characters.min(name.len() - FIXED)
    } else {
        let wide = name.get(FIXED).is_some_and(|flags| flags & 1 != 0);
        1 + characters * (1 + usize::from(wide))
    };
    let Some(formula) = name.get(FIXED + text..FIXED + text + declared) else {
        return Shape::Skipped;
    };
    let (needed, reference) = match (formula.first(), biff5) {
        (Some(0x3A | 0x5A | 0x7A), true) => (18, true),
        (Some(0x3A | 0x5A | 0x7A), false) => (7, true),
        (Some(0x3B | 0x5B | 0x7B), true) => (21, true),
        (Some(0x3B | 0x5B | 0x7B), false) => (11, true),
        (Some(0x3C | 0x5C | 0x7C | 0x3D | 0x5D | 0x7D), true) => (13, false),
        (Some(0x3C | 0x5C | 0x7C | 0x3D | 0x5D | 0x7D), false) => (3, false),
        _ => (0, false),
    };
    if formula.len() < needed && reference {
        Shape::Unusable
    } else if formula.len() < needed {
        Shape::Skipped
    } else {
        Shape::Parsable
    }
}

fn refusal(record: &Header, name: &str, why: &str) -> String {
    format!(
        "invalid-data: the {name} record with id {:#06x} at offset {} of the workbook stream is {} bytes long, {why}, so the workbook cannot be read; re-save the workbook in a spreadsheet application",
        record.kind, record.start, record.length
    )
}

fn too_short(record: &Header) -> Option<String> {
    let (name, needed, what) = match record.kind {
        BOUND_SHEET => ("BOUNDSHEET", BOUND_SHEET_FIXED, "visibility and sheet type"),
        SUBSTREAM_BOF => ("BOF", WORD, "BIFF version"),
        CODEPAGE => ("CODEPAGE", WORD, "code page"),
        DATEMODE => ("DATEMODE", WORD, "date system"),
        EXTERN_SHEET => ("EXTERNSHEET", WORD, "sheet reference count"),
        _ => return None,
    };
    (record.length < needed).then(|| {
        refusal(
            record,
            name,
            &format!("shorter than the {needed} bytes of {what}"),
        )
    })
}

fn skip(stream: &Stream<'_>, globals: &mut Globals, record: &Header) -> Option<()> {
    let id = SKIPPED.to_le_bytes();
    put(stream, &mut globals.edits, record.start, &id)
}

fn walk(stream: &mut Stream<'_>) -> Option<Result<Option<Globals>, String>> {
    stream.position = 0;
    let first = header(stream)?;
    if let Some(refused) = too_short(&first).filter(|_| first.kind == SUBSTREAM_BOF) {
        return Some(Err(refused));
    }
    if first.kind & 0xFF != BOF || first.length < 2 {
        return None;
    }
    let Opening {
        mut biff8,
        alternate_ids,
        names_read,
    } = opening(stream, &first)?;
    stream.position = first.end();
    let mut globals = Globals {
        sheets: Vec::new(),
        end: stream.size,
        alternate_ids,
        edits: Vec::new(),
    };
    while let Some(record) = header(stream) {
        if let Some(refused) = too_short(&record) {
            if record.kind != EXTERN_SHEET || biff8 {
                return Some(Err(refused));
            }
            skip(stream, &mut globals, &record)?;
        }
        match record.kind {
            SUBSTREAM_BOF => {
                let version = body(stream, &record)?;
                biff8 = biff8_after(u16_at(&version, 0)?, &version);
            }
            EOF => {
                globals.end = record.end();
                break;
            }
            BOUND_SHEET => {
                let mut position = [0; 4];
                stream.read(&mut position)?;
                let target = u64::from(u32_at(&position, 0)?);
                if target > stream.size {
                    let why = format!(
                        "holds the sheet position {target}, past the end of the {} bytes of the workbook stream",
                        stream.size
                    );
                    return Some(Err(refusal(&record, "BOUNDSHEET", &why)));
                }
                globals.sheets.push(target);
            }
            NAME if record.length < FIXED && !names_read => skip(stream, &mut globals, &record)?,
            NAME if record.length < FIXED => {
                let why =
                    format!("shorter than the {FIXED} bytes of a defined name's fixed fields");
                return Some(Err(refusal(&record, "NAME", &why)));
            }
            NAME => {
                let name = body(stream, &record)?;
                match shape(&name, !biff8) {
                    Shape::Parsable => {}
                    Shape::Skipped => skip(stream, &mut globals, &record)?,
                    Shape::Unusable if !names_read => skip(stream, &mut globals, &record)?,
                    Shape::Unusable => {
                        let why = "its formula is a 3-D reference with fewer bytes than the reference holds";
                        return Some(Err(refusal(&record, "NAME", why)));
                    }
                }
            }
            _ => {}
        }
        stream.position = record.end();
    }
    Some(Ok(Some(globals)))
}

pub(super) fn globals(stream: &mut Stream<'_>) -> Result<Option<Globals>, String> {
    walk(stream).unwrap_or(Ok(None))
}
