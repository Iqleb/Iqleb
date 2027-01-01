use super::*;

pub(super) const FORMS: [&str; 4] = ["tEXt", "zTXt", "iTXt", "iTXt-z"];
pub(super) const KEYWORDS: [&str; 2] = ["Raw profile type exif", "Raw profile type APP1"];

pub(super) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub(super) fn unhex(text: &str) -> Vec<u8> {
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
        .collect()
}

pub(super) fn exif_payload(orientation: u16) -> Vec<u8> {
    let chunk = exif_chunk(orientation);
    [b"Exif\0\0".as_slice(), &chunk[8..chunk.len() - 4]].concat()
}

pub(super) fn profile_text(payload: &[u8]) -> Vec<u8> {
    format!("\nexif\n{:8}\n{}\n", payload.len(), hex(payload)).into_bytes()
}

pub(super) fn good_text(orientation: u16) -> Vec<u8> {
    profile_text(&exif_payload(orientation))
}

pub(super) fn text_chunk(form: &str, keyword: &str, text: &[u8]) -> Vec<u8> {
    let key = [keyword.as_bytes(), b"\0"].concat();
    match form {
        "tEXt" => png_chunk(b"tEXt", &[key, text.to_vec()].concat()),
        "zTXt" => png_chunk(b"zTXt", &[key, vec![0], stored_zlib(text)].concat()),
        "iTXt" => png_chunk(
            b"iTXt",
            &[key, b"\0\0\0\0".to_vec(), text.to_vec()].concat(),
        ),
        _ => png_chunk(
            b"iTXt",
            &[key, vec![1, 0, 0, 0], stored_zlib(text)].concat(),
        ),
    }
}

pub(super) fn zlib_text_chunk(text: &[u8]) -> Vec<u8> {
    png_chunk(
        b"zTXt",
        &[b"Raw profile type exif\0\0".to_vec(), text.to_vec()].concat(),
    )
}

struct Bits {
    bytes: Vec<u8>,
    used: u32,
}

impl Bits {
    fn put(&mut self, value: u32, count: u32) {
        for i in 0..count {
            if self.used.is_multiple_of(8) {
                self.bytes.push(0);
            }
            *self.bytes.last_mut().unwrap() |= (((value >> i) & 1) as u8) << (self.used % 8);
            self.used += 1;
        }
    }

    fn code(&mut self, value: u32, count: u32) {
        for i in (0..count).rev() {
            self.put((value >> i) & 1, 1);
        }
    }
}

pub(super) fn repeated_zlib(prefix: &[u8], filler: u8, extra: usize) -> Vec<u8> {
    let mut bits = Bits {
        bytes: Vec::new(),
        used: 0,
    };
    bits.put(1, 1);
    bits.put(1, 2);
    let literal = |bits: &mut Bits, byte: u8| {
        if byte < 144 {
            bits.code(0x30 + u32::from(byte), 8);
        } else {
            bits.code(0x190 + u32::from(byte) - 144, 9);
        }
    };
    for &byte in prefix.iter().chain(&[filler]) {
        literal(&mut bits, byte);
    }
    for _ in 0..extra.div_ceil(258) {
        bits.code(0xc5, 8);
        bits.code(0, 5);
    }
    bits.code(0, 7);
    [vec![0x78, 0x01], bits.bytes, vec![0; 4]].concat()
}

pub(super) fn dynamic_bomb_zlib(matches: usize) -> Vec<u8> {
    let mut bits = Bits {
        bytes: Vec::new(),
        used: 0,
    };
    bits.put(1, 1);
    bits.put(2, 2);
    bits.put(29, 5);
    bits.put(0, 5);
    bits.put(14, 4);
    for length in [0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 2] {
        bits.put(length, 3);
    }
    let zeros = |bits: &mut Bits, count: u32| {
        bits.code(0, 1);
        bits.put(count - 11, 7);
    };
    zeros(&mut bits, 122);
    bits.code(0b11, 2);
    zeros(&mut bits, 133);
    bits.code(0b11, 2);
    zeros(&mut bits, 28);
    bits.code(0b10, 2);
    bits.code(0b10, 2);
    bits.code(0b10, 2);
    for _ in 0..matches {
        bits.code(0, 1);
        bits.code(0, 1);
    }
    bits.code(0b11, 2);
    [vec![0x78, 0x01], bits.bytes, vec![0; 4]].concat()
}

pub(super) fn stored_blocks_zlib(prefix: &[u8], total: usize) -> Vec<u8> {
    let mut data = prefix.to_vec();
    data.resize(total, b' ');
    let blocks: Vec<&[u8]> = data.chunks(65_535).collect();
    let mut out = vec![0x78, 0x01];
    for (i, block) in blocks.iter().enumerate() {
        out.push(u8::from(i + 1 == blocks.len()));
        out.extend_from_slice(&(block.len() as u16).to_le_bytes());
        out.extend_from_slice(&(!(block.len() as u16)).to_le_bytes());
        out.extend_from_slice(block);
    }
    out.extend_from_slice(&[0; 4]);
    out
}

pub(super) fn raw_profile_data(zlib: &[u8]) -> Vec<u8> {
    [KEYWORDS[0].as_bytes(), b"\0\0", zlib].concat()
}

pub(super) const DYNAMIC_ZLIB_HEX: &str = concat!(
    "78da5dd2cd6d25300845e1fdab624a30bf8672c0c6d27430e5e726d9cd1142ac3ff1997f7fdfe7cf7722fc51dbe1e9be",
    "90a626178e58bf1186b1e5f7fec9d7ffed35e47459f98848296bdab2b0e7eeb36d9fd0e8e4aca28a5ebd7b8e9f7bf59e",
    "91a9c72f97ad4b4acdc22524a94bb73e73bb6e7eb6ec0e8e4ccac857bba6adefd1d3576e0d4dbef5f6d2d5c4544c1cb2",
    "64cba8eb35b5e3e2b57967ac8878e93965755abb0f9fba7463d6ec99e78b571251d0e3cd23265755dbc4cac973afbdf7",
    "0b8f9b96a7a4bab9f3d089f3eebe3336f7e98fdf83c8b04144a521524616be7c43c4f785c8498108574224fa4164ae41",
    "44a7215270be647420d2c210210d886c1b88dcad10912888642d88bc7688d83910e96188d00b881c1288302744421e44",
    "c60c22ea0d910a8ac8951b225e1722e70844f82644621e446415449217449e38444c0f44da1922b403223b0622b71422",
    "d20591bc0b226f1c2286df095ab421e27c21725420c29610097f10993088683644aaa9e3f3050e1db14d",
);
