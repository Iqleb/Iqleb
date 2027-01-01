pub(super) const GROUP: usize = 8;
const LONGEST_LITERAL_GROUPS: usize = 63;
const PACKED_BYTES: usize = 32;

pub(super) fn varint(out: &mut Vec<u8>, mut value: u64) {
    while value > 0x7f {
        out.push(value as u8 | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}

pub(super) fn width_of(largest: u32) -> usize {
    (u32::BITS - largest.leading_zeros()) as usize
}

pub(super) fn packed(values: &[u32; GROUP], width: usize) -> [u8; PACKED_BYTES] {
    let pair = |at: usize| u64::from(values[at]) | u64::from(values[at + 1]) << width;
    let half = |at: usize| u128::from(pair(at)) | u128::from(pair(at + 2)) << (2 * width);
    let (low, high, shift) = (half(0), half(4), 4 * width);
    let (first, second) = if shift == 128 {
        (low, high)
    } else {
        (
            low | high << shift,
            if shift == 0 { 0 } else { high >> (128 - shift) },
        )
    };
    let mut bytes = [0; PACKED_BYTES];
    bytes[..16].copy_from_slice(&first.to_le_bytes());
    bytes[16..].copy_from_slice(&second.to_le_bytes());
    bytes
}

fn run_length(values: &[u32]) -> usize {
    values
        .iter()
        .position(|&value| value != values[0])
        .unwrap_or(values.len())
}

pub(super) fn repeated(out: &mut Vec<u8>, width: usize, value: u32, count: usize) {
    varint(out, (count as u64) << 1);
    out.extend_from_slice(&value.to_le_bytes()[..width.div_ceil(8)]);
}

pub(super) fn append(out: &mut Vec<u8>, width: usize, mut values: &[u32]) {
    while !values.is_empty() {
        let run = run_length(values);
        if run >= GROUP || run == values.len() {
            repeated(out, width, values[0], run);
            values = &values[run..];
            continue;
        }
        let header = out.len();
        out.push(0);
        let mut groups = 0;
        while groups < LONGEST_LITERAL_GROUPS && !values.is_empty() {
            let mut last = [0; GROUP];
            let taken = values.len().min(GROUP);
            let group = match values.first_chunk::<GROUP>() {
                Some(group) if group.iter().all(|value| *value == group[0]) => break,
                Some(group) => group,
                None => {
                    last[..taken].copy_from_slice(values);
                    &last
                }
            };
            out.extend_from_slice(&packed(group, width)[..width]);
            values = &values[taken..];
            groups += 1;
        }
        out[header] = (groups as u8) << 1 | 1;
    }
}
