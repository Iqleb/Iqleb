use super::*;

pub(super) fn check_selector(input: &Path, format: InputFormat) -> Result<(), String> {
    const FLAGS: &str = "a --sheet or --table selector";
    if format == InputFormat::Mbox {
        return Err(format!(
            "'{}' is a mailbox — inspect reports the whole mailbox; list its messages with --list-sheets and convert one with --message N.",
            input.display()
        ));
    }
    if format.has_sheets()
        || format.family() == iqleb_core::Family::Image
        || format == InputFormat::Pdf
    {
        return crate::fanout::check_selector(input, (format, None), FLAGS);
    }
    Err(crate::fanout::selector_refusal(input, format, FLAGS, false))
}

pub(super) fn all_refusal(format: InputFormat) -> String {
    if format.family() == iqleb_core::Family::Image {
        return "inspect reports one frame at a time; pass a frame number such as '--sheet 0' (the first frame)".to_string();
    }
    "inspect reports one sheet or table at a time; run 'iqleb inspect <file> --list-sheets' and pass a name or index ('all' is reserved in any letter case unless a sheet or table has exactly that name; a sheet literally named 'all' is reachable by its index)".to_string()
}

pub(super) fn check_frame(input: &Path, selector: &SheetSelector) -> Result<(), String> {
    match selector {
        SheetSelector::Index(index) | SheetSelector::Numeric { index, .. } => {
            let count = iqleb_core::frame_count(input).map_err(|error| error.to_string())?;
            if *index >= count {
                return Err(IqlebError::FrameIndexOutOfRange {
                    path: input.display().to_string(),
                    index: *index,
                    count,
                }
                .to_string());
            }
            Ok(())
        }
        SheetSelector::Name(name) => Err(format!(
            "{} '{name}' is not a valid frame number (a whole number from 0).",
            crate::inputs::typed_selector_flag()
        )),
        SheetSelector::All => Ok(()),
    }
}
