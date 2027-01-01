use crate::format::CodePage;
use crate::read::code_page::decode_byte;

const WINDOWS_1252_C1: [u16; 32] = [
    0x20AC, 0, 0x201A, 0x0192, 0x201E, 0x2026, 0x2020, 0x2021, 0x02C6, 0x2030, 0x0160, 0x2039,
    0x0152, 0, 0x017D, 0, 0, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022, 0x2013, 0x2014, 0x02DC,
    0x2122, 0x0161, 0x203A, 0x0153, 0, 0x017E, 0x0178,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::rich_content) enum Charset {
    Windows1252,
    CodePage(CodePage),
    Utf8,
    Unreadable(u16),
}

impl Charset {
    pub(super) fn from_number(number: u16) -> Self {
        match number {
            1252 => Self::Windows1252,
            65001 => Self::Utf8,
            _ => CodePage::ALL
                .into_iter()
                .find(|page| page.number() == number)
                .map_or(Self::Unreadable(number), Self::CodePage),
        }
    }

    pub(super) fn from_font_charset(charset: i32) -> Option<Self> {
        let number = match charset {
            77 => 10_000,
            78 => 10_001,
            79 => 10_003,
            80 => 10_008,
            81 => 10_002,
            128 => 932,
            129 => 949,
            130 => 1361,
            134 => 936,
            136 => 950,
            161 => 1253,
            162 => 1254,
            163 => 1258,
            177 => 1255,
            178 => 1256,
            186 => 1257,
            204 => 1251,
            222 => 874,
            238 => 1250,
            _ => return None,
        };
        Some(Self::from_number(number))
    }

    pub(in crate::rich_content) fn decode(self, byte: u8) -> Option<char> {
        match self {
            _ if byte < 0x80 => Some(char::from(byte)),
            Self::Windows1252 => match byte {
                0x80..=0x9F => match WINDOWS_1252_C1[usize::from(byte - 0x80)] {
                    0 => None,
                    code => char::from_u32(u32::from(code)),
                },
                _ => Some(char::from(byte)),
            },
            Self::CodePage(page) => decode_byte(page, byte),
            Self::Utf8 | Self::Unreadable(_) => None,
        }
    }
}
