use super::u16_at;

pub(in crate::read::excel) fn describe(head: &[u8]) -> Option<String> {
    let (excel, biff) = match (u16_at(head, 0)?, u16_at(head, 2)?) {
        (0x0009, 4) => ("2.x", "BIFF2"),
        (0x0209, 6) => ("3.0", "BIFF3"),
        (0x0409, 6) => ("4.0", "BIFF4"),
        (0x0809, 8..) => match u16_at(head, 4)? {
            0x0500 => ("5.0/95", "BIFF5"),
            0x0600 => ("97-2003", "BIFF8"),
            _ => return None,
        },
        _ => return None,
    };
    Some(format!(
        "an Excel {excel} worksheet ({biff} without a compound file), which Iqleb can't read; it reads .xls workbooks saved as BIFF5 or BIFF8 inside a compound file, so save it as .xlsx or as .xls in a current Excel"
    ))
}
