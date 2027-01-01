mod tables;

use crate::format::CodePage;

fn table(page: CodePage) -> &'static [u16; 128] {
    match page {
        CodePage::Cp437 => &tables::TABLE_437,
        CodePage::Cp720 => &tables::TABLE_720,
        CodePage::Cp737 => &tables::TABLE_737,
        CodePage::Cp850 => &tables::TABLE_850,
        CodePage::Cp852 => &tables::TABLE_852,
        CodePage::Cp857 => &tables::TABLE_857,
        CodePage::Cp860 => &tables::TABLE_860,
        CodePage::Cp861 => &tables::TABLE_861,
        CodePage::Cp862 => &tables::TABLE_862,
        CodePage::Cp863 => &tables::TABLE_863,
        CodePage::Cp864 => &tables::TABLE_864,
        CodePage::Cp865 => &tables::TABLE_865,
        CodePage::Cp866 => &tables::TABLE_866,
        CodePage::Windows874 => &tables::TABLE_874,
        CodePage::Windows1250 => &tables::TABLE_1250,
        CodePage::Windows1251 => &tables::TABLE_1251,
        CodePage::Windows1253 => &tables::TABLE_1253,
        CodePage::Windows1254 => &tables::TABLE_1254,
        CodePage::Windows1255 => &tables::TABLE_1255,
        CodePage::Windows1256 => &tables::TABLE_1256,
        CodePage::Windows1257 => &tables::TABLE_1257,
        CodePage::Iso8859_6 => &tables::TABLE_ISO_8859_6,
    }
}

pub(crate) fn decode_byte(page: CodePage, byte: u8) -> Option<char> {
    if byte < 0x80 {
        return Some(char::from(byte));
    }
    match table(page)[usize::from(byte - 0x80)] {
        tables::UNMAPPED => None,
        code => char::from_u32(u32::from(code)),
    }
}
