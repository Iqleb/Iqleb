pub(super) const BLOCK: usize = 512;
pub(super) const OCTAL_SIZE_MAX: u64 = 0o777_7777_7777;
pub(super) const OCTAL_ID_MAX: u64 = 0o777_7777;

pub(super) fn checksum_matches(block: &[u8; BLOCK]) -> bool {
    let stored = parse_octal(&block[148..156]);
    let (unsigned, signed) = block
        .iter()
        .enumerate()
        .fold((0_u64, 0_i64), |sums, (at, byte)| {
            let byte = if (148..156).contains(&at) {
                b' '
            } else {
                *byte
            };
            (sums.0 + u64::from(byte), sums.1 + i64::from(byte as i8))
        });
    stored.is_some_and(|stored| stored == unsigned || i64::try_from(stored) == Ok(signed))
}

pub(crate) fn looks_like_tar(block: &[u8]) -> bool {
    let Ok(block) = <&[u8; BLOCK]>::try_from(block) else {
        return false;
    };
    block.iter().all(|byte| *byte == 0) || checksum_matches(block)
}

fn parse_octal(field: &[u8]) -> Option<u64> {
    let text: Vec<u8> = field
        .iter()
        .copied()
        .skip_while(|byte| *byte == b' ')
        .take_while(|byte| *byte != 0 && *byte != b' ')
        .collect();
    if text.is_empty() {
        return Some(0);
    }
    text.iter().try_fold(0_u64, |value, byte| {
        if !(b'0'..=b'7').contains(byte) {
            return None;
        }
        value.checked_mul(8)?.checked_add(u64::from(byte - b'0'))
    })
}

pub(super) fn parse_number(field: &[u8]) -> Option<i64> {
    match field.first() {
        Some(0x80) => field[1..].iter().try_fold(0_i64, |value, byte| {
            value.checked_mul(256)?.checked_add(i64::from(*byte))
        }),
        Some(0xff) => {
            let magnitude = field[1..].iter().try_fold(0_i64, |value, byte| {
                value.checked_mul(256)?.checked_add(i64::from(!byte))
            })?;
            Some(-magnitude - 1)
        }
        _ => parse_octal(field).and_then(|value| i64::try_from(value).ok()),
    }
}

pub(super) fn text(field: &[u8]) -> &[u8] {
    let end = field
        .iter()
        .position(|byte| *byte == 0)
        .unwrap_or(field.len());
    &field[..end]
}

pub(super) fn put_octal(field: &mut [u8], value: u64) {
    let digits = field.len() - 1;
    let text = format!("{value:0digits$o}");
    field[..digits].copy_from_slice(&text.as_bytes()[text.len() - digits..]);
    field[digits] = 0;
}

pub(super) fn seal(block: &mut [u8; BLOCK]) {
    block[148..156].fill(b' ');
    let sum: u64 = block.iter().map(|byte| u64::from(*byte)).sum();
    let text = format!("{sum:06o}\0 ");
    block[148..156].copy_from_slice(text.as_bytes());
}

pub(super) fn padding(size: u64) -> u64 {
    (BLOCK as u64 - size % BLOCK as u64) % BLOCK as u64
}
