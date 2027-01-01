use super::super::delta::{
    bits_at, well_formed, widest_prefixed_value, widest_suffix_length, Delta,
};
use super::support::{uleb, zigzag};

fn pack(values: &[u64], width: u32, per: usize, out: &mut Vec<u8>) {
    let mut bits = 0u128;
    let mut held = 0u32;
    for index in 0..per {
        bits |= u128::from(values.get(index).copied().unwrap_or(0)) << held;
        held += width;
        while held >= 8 {
            out.push(bits as u8);
            bits >>= 8;
            held -= 8;
        }
    }
}

fn encode(values: &[i64]) -> Vec<u8> {
    encode_with(values, 128, 4)
}

fn encode_with(values: &[i64], block_size: usize, miniblocks: usize) -> Vec<u8> {
    let per = block_size / miniblocks;
    let mut out = Vec::new();
    uleb(block_size as u64, &mut out);
    uleb(miniblocks as u64, &mut out);
    uleb(values.len() as u64, &mut out);
    zigzag(values.first().copied().unwrap_or(0), &mut out);
    let deltas: Vec<i64> = values.windows(2).map(|w| w[1].wrapping_sub(w[0])).collect();
    for block in deltas.chunks(block_size) {
        let min = *block.iter().min().unwrap();
        zigzag(min, &mut out);
        let shifted: Vec<u64> = block.iter().map(|d| d.wrapping_sub(min) as u64).collect();
        let used = shifted.len().div_ceil(per);
        let widths: Vec<u32> = (0..miniblocks)
            .map(|k| {
                shifted
                    .iter()
                    .skip(k * per)
                    .take(per)
                    .map(|v| 64 - v.leading_zeros())
                    .max()
                    .unwrap_or(0)
            })
            .collect();
        out.extend(widths.iter().map(|w| *w as u8));
        for (k, width) in widths.iter().enumerate().take(used) {
            let part: Vec<u64> = shifted.iter().skip(k * per).take(per).copied().collect();
            pack(&part, *width, per, &mut out);
        }
    }
    out
}

fn drain(data: &[u8], bits: u32, max: u64) -> Option<Vec<i64>> {
    let mut stream = Delta::new(data, bits, max)?;
    let mut out = Vec::new();
    while let Some(Some(value)) = stream.next_value() {
        out.push(value);
    }
    (out.len() as u64 == stream.total).then_some(out)
}

fn sequence(count: usize) -> Vec<i64> {
    let mut value = -40i64;
    (0..count)
        .map(|i| {
            value += (i as i64 * 37 % 91) - 30;
            value
        })
        .collect()
}

#[test]
fn a_stream_decodes_to_the_values_it_encodes() {
    for count in [0, 1, 2, 31, 32, 33, 128, 129, 130, 160, 161, 300, 513] {
        let values = sequence(count);
        let data = encode(&values);
        assert_eq!(drain(&data, 64, count as u64).unwrap(), values, "{count}");
        assert!(well_formed(&data, 64, count as u64), "{count}");
    }
}

#[test]
fn a_stream_decodes_at_other_block_shapes() {
    let values = sequence(700);
    for (block, minis) in [(128, 1), (256, 2), (256, 8), (512, 16), (1024, 4)] {
        let data = encode_with(&values, block, minis);
        assert_eq!(drain(&data, 64, 700).unwrap(), values, "{block}x{minis}");
    }
}

#[test]
fn the_value_count_may_equal_the_page_count_but_not_exceed_it() {
    let data = encode(&sequence(300));
    assert!(well_formed(&data, 64, 300));
    assert!(!well_formed(&data, 64, 299));
    assert!(drain(&data, 64, 299).is_none());
}

#[test]
fn a_header_that_is_not_a_delta_header_is_refused() {
    let data = encode(&sequence(300));
    let mut three = data.clone();
    three[2] = 3;
    let mut zero = data.clone();
    zero[2] = 0;
    let mut ragged = data.clone();
    ragged[0] = 0x81;
    let mut empty_block = data.clone();
    empty_block[0] = 0;
    empty_block[1] = 0;
    let mut thin = encode_with(&sequence(300), 128, 8);
    thin[2] = 8;
    for broken in [&three, &zero, &ragged, &empty_block, &thin] {
        assert!(!well_formed(broken, 64, 300));
    }
    assert!(!well_formed(&[], 64, 300));
    assert!(!well_formed(&[0x80], 64, 300));
}

#[test]
fn a_bit_width_above_the_type_width_is_refused() {
    let values: Vec<i64> = (0..40).map(|i| (i % 2) * 5_000_000_000 + i).collect();
    let data = encode(&values);
    assert!(well_formed(&data, 64, 40));
    assert!(!well_formed(&data, 32, 40));
    let small: Vec<i64> = (0..40).map(|i| i * 5).collect();
    let fits = encode(&small);
    let widths = 6;
    assert!(well_formed(&fits, 32, 40));
    let mut over = fits.clone();
    over.extend([0; 132]);
    over[widths] = 33;
    assert!(!well_formed(&over, 32, 40));
    over[widths] = 32;
    assert!(well_formed(&over, 32, 40));
}

#[test]
fn a_truncated_stream_is_refused() {
    let data = encode(&sequence(300));
    for cut in [1, 2, 8, data.len() / 2, data.len() - 1] {
        assert!(!well_formed(&data[..data.len() - cut], 64, 300), "{cut}");
        assert!(drain(&data[..data.len() - cut], 64, 300).is_none(), "{cut}");
    }
}

#[test]
fn the_end_of_a_stream_is_where_the_last_needed_miniblock_ends() {
    for count in [1, 2, 33, 129, 161, 300] {
        let data = encode(&sequence(count));
        let mut stream = Delta::new(&data, 64, count as u64).unwrap();
        while let Some(Some(_)) = stream.next_value() {}
        assert_eq!(stream.end(), data.len(), "{count}");
    }
}

#[test]
fn thirty_two_bit_streams_wrap_like_thirty_two_bit_integers() {
    let data = encode(&[2_147_483_647, 2_147_483_648]);
    assert_eq!(
        drain(&data, 32, 2).unwrap(),
        vec![2_147_483_647, -2_147_483_648]
    );
    assert_eq!(
        drain(&data, 64, 2).unwrap(),
        vec![2_147_483_647, 2_147_483_648]
    );
}

fn prefix_lengths_agree(data: &[u8], max_values: u64) -> bool {
    widest_prefixed_value(data, max_values).is_some()
}

fn byte_array_page(prefixes: &[i64], suffixes: &[i64], body: usize) -> Vec<u8> {
    let mut page = encode(prefixes);
    page.extend(encode(suffixes));
    page.extend(vec![b'x'; body]);
    page
}

#[test]
fn a_delta_byte_array_page_with_consistent_lengths_is_accepted() {
    let page = byte_array_page(&[0, 5, 5, 3], &[6, 1, 2, 4], 13);
    assert!(prefix_lengths_agree(&page, 4));
    assert!(prefix_lengths_agree(&page, 5));
    assert!(prefix_lengths_agree(&byte_array_page(&[], &[], 0), 0));
    assert!(prefix_lengths_agree(&byte_array_page(&[0], &[3], 3), 1));
}

#[test]
fn a_prefix_may_equal_the_previous_value_length_but_not_exceed_it() {
    assert!(prefix_lengths_agree(
        &byte_array_page(&[0, 6], &[6, 0], 6),
        2
    ));
    assert!(!prefix_lengths_agree(
        &byte_array_page(&[0, 7], &[6, 0], 6),
        2
    ));
    assert!(prefix_lengths_agree(
        &byte_array_page(&[0, 6, 6], &[6, 1, 0], 7),
        3
    ));
    assert!(!prefix_lengths_agree(
        &byte_array_page(&[0, 6, 8], &[6, 1, 0], 7),
        3
    ));
}

#[test]
fn the_first_prefix_is_zero_and_no_prefix_is_negative() {
    assert!(!prefix_lengths_agree(
        &byte_array_page(&[1, 1], &[6, 1], 7),
        2
    ));
    assert!(!prefix_lengths_agree(
        &byte_array_page(&[0, -1], &[6, 1], 7),
        2
    ));
    assert!(!prefix_lengths_agree(
        &byte_array_page(&[0, 3, -2, 0], &[6, 1, 1, 1], 9),
        4
    ));
    assert!(!prefix_lengths_agree(
        &byte_array_page(&[-1, 0], &[6, 1], 7),
        2
    ));
}

#[test]
fn a_negative_suffix_length_is_refused() {
    assert!(!prefix_lengths_agree(
        &byte_array_page(&[0, 0], &[6, -1], 5),
        2
    ));
    assert!(prefix_lengths_agree(
        &byte_array_page(&[0, 0], &[6, 0], 6),
        2
    ));
}

#[test]
fn the_suffix_bytes_must_fit_in_the_page() {
    assert!(prefix_lengths_agree(
        &byte_array_page(&[0, 2], &[6, 1], 7),
        2
    ));
    assert!(!prefix_lengths_agree(
        &byte_array_page(&[0, 2], &[6, 1], 6),
        2
    ));
}

#[test]
fn prefix_and_suffix_streams_must_hold_the_same_number_of_values() {
    assert!(!prefix_lengths_agree(
        &byte_array_page(&[0, 2, 2], &[6, 1], 7),
        3
    ));
    assert!(!prefix_lengths_agree(
        &byte_array_page(&[0, 2], &[6, 1, 1], 8),
        3
    ));
}

#[test]
fn a_prefix_length_that_wraps_in_thirty_two_bits_is_refused() {
    let wrapped = byte_array_page(&[0, 2_147_483_648], &[6, 1], 7);
    assert!(!prefix_lengths_agree(&wrapped, 2));
}

#[test]
fn a_damaged_prefix_stream_is_refused() {
    let page = byte_array_page(&[0, 5, 5, 3], &[6, 1, 2, 4], 13);
    assert!(!prefix_lengths_agree(&page[..6], 4));
    assert!(!prefix_lengths_agree(&[], 4));
    let mut wide = page.clone();
    wide[6] = 99;
    assert!(!prefix_lengths_agree(&wide, 4));
}

#[test]
fn a_delta_length_page_accepts_lengths_that_fit_and_refuses_the_rest() {
    let page = |lengths: &[i64], body: usize| {
        let mut page = encode(lengths);
        page.extend(vec![b'x'; body]);
        page
    };
    assert_eq!(widest_suffix_length(&page(&[3, 0, 4], 7), 3), Some(4));
    assert_eq!(widest_suffix_length(&page(&[5, 1, 2], 8), 3), Some(5));
    assert_eq!(widest_suffix_length(&page(&[], 0), 0), Some(0));
    assert!(!suffix_lengths_agree(&page(&[3, 0, 4], 6), 3));
    assert!(!suffix_lengths_agree(&page(&[3, -1, 4], 7), 3));
    assert!(!suffix_lengths_agree(&page(&[3, 0, 4], 7), 2));
    assert!(!suffix_lengths_agree(&[], 3));
}

#[test]
fn a_miniblock_count_that_does_not_divide_the_block_size_is_refused() {
    for (miniblocks, accepted) in [(129u64, false), (3, false), (5, false), (4, true)] {
        let mut header = Vec::new();
        uleb(128, &mut header);
        uleb(miniblocks, &mut header);
        uleb(1, &mut header);
        zigzag(0, &mut header);
        assert_eq!(
            Delta::new(&header, 32, 1).is_some(),
            accepted,
            "{miniblocks}"
        );
    }
}

#[test]
fn a_block_of_fewer_than_128_values_is_refused_even_when_its_miniblocks_divide_evenly() {
    let values = sequence(100);
    assert!(well_formed(&encode_with(&values, 128, 4), 64, 100));
    assert!(!well_formed(&encode_with(&values, 64, 2), 64, 100));
    assert!(!well_formed(&encode_with(&values, 32, 1), 64, 100));
}

#[test]
fn a_length_stream_cut_after_its_header_is_refused() {
    let lengths: Vec<i64> = (0..300).map(|i| i % 7).collect();
    let data = encode(&lengths);
    let header_only = &data[..6];
    assert!(Delta::new(header_only, 32, 300).is_none());
    assert!(!suffix_lengths_agree(header_only, 300));
    assert!(!suffix_lengths_agree(&data[..data.len() - 1], 300));
    let mut whole = data.clone();
    whole.extend(vec![b'x'; 900]);
    assert!(suffix_lengths_agree(&whole, 300));
}

#[test]
fn a_page_with_no_suffix_stream_is_refused() {
    let prefixes_only = encode(&[0, 2, 2]);
    assert!(!prefix_lengths_agree(&prefixes_only, 3));
    let mut garbage = prefixes_only.clone();
    garbage.extend([0xff; 3]);
    assert!(!prefix_lengths_agree(&garbage, 3));
    let mut wrong_header = prefixes_only;
    wrong_header.extend(encode_with(&[6, 1, 1], 64, 2));
    wrong_header.extend(b"abcdefgh");
    assert!(!prefix_lengths_agree(&wrong_header, 3));
}

#[test]
fn bits_are_read_the_same_near_and_at_the_end_of_the_data() {
    let data: Vec<u8> = (0..40u32).map(|i| (i * 53 + 7) as u8).collect();
    for width in 1..=64u32 {
        for bit in [0usize, 1, 7, 8, 9, 63, 64, 100, 255 - width as usize] {
            if bit + width as usize > data.len() * 8 {
                continue;
            }
            let expected = (0..width).fold(0u64, |acc, k| {
                let at = bit + k as usize;
                acc | u64::from(data[at / 8] >> (at % 8) & 1) << k
            });
            assert_eq!(bits_at(&data, bit, width), expected, "{width} at {bit}");
            let tail = &data[..(bit + width as usize).div_ceil(8)];
            assert_eq!(bits_at(tail, bit, width), expected, "{width} at {bit} tail");
        }
    }
}

fn crafted(block_size: u64, miniblocks: u64, width: u8, total: u64, tail: usize) -> Vec<u8> {
    let mut out = Vec::new();
    uleb(block_size, &mut out);
    uleb(miniblocks, &mut out);
    uleb(total, &mut out);
    zigzag(0, &mut out);
    zigzag(0, &mut out);
    out.extend(std::iter::repeat_n(width, miniblocks as usize));
    out.extend(vec![0; tail]);
    out
}

#[test]
fn a_miniblock_whose_byte_length_overflows_is_refused_without_panicking() {
    let aligned = 255 * 128;
    let shapes = [
        (1u64 << 62, 1u64),
        (1 << 63, 1),
        (1 << 62, 4),
        ((1 << 62) / aligned * aligned, 255),
        ((1u64 << 32) + 128, 1),
        (1 << 32, 1),
        (aligned << 40, 255),
        (u64::MAX, 1),
        (u64::MAX - 127, 1),
    ];
    for (block_size, miniblocks) in shapes {
        for width in [1u8, 32, 64] {
            let data = crafted(block_size, miniblocks, width, 3, 64);
            let label = format!("{block_size}x{miniblocks} width {width}");
            assert!(!well_formed(&data, 64, 3), "{label}");
            assert!(!suffix_lengths_agree(&data, 3), "{label}");
            assert!(!prefix_lengths_agree(&data, 3), "{label}");
        }
    }
}

fn constant_stream(first: i64, total: u64, widths: [u8; 4]) -> Vec<u8> {
    let mut out = Vec::new();
    uleb(128, &mut out);
    uleb(4, &mut out);
    uleb(total, &mut out);
    zigzag(first, &mut out);
    zigzag(0, &mut out);
    out.extend(widths);
    out.extend(vec![0; 4 * widths[0] as usize]);
    out
}

#[test]
fn a_length_stream_may_declare_a_width_of_thirty_two_but_not_thirty_three() {
    for (width, accepted) in [(31u8, true), (32, true), (33, false)] {
        let widths = [width, 0, 0, 0];
        let mut suffix_page = constant_stream(3, 5, widths);
        suffix_page.extend(vec![b'x'; 15]);
        assert_eq!(suffix_lengths_agree(&suffix_page, 5), accepted, "{width}");
        let mut prefix_page = constant_stream(0, 5, widths);
        prefix_page.extend(constant_stream(3, 5, [1, 0, 0, 0]));
        prefix_page.extend(vec![b'x'; 15]);
        assert_eq!(prefix_lengths_agree(&prefix_page, 5), accepted, "{width}");
        let mut suffix_stream_page = constant_stream(0, 5, [1, 0, 0, 0]);
        suffix_stream_page.extend(constant_stream(3, 5, widths));
        suffix_stream_page.extend(vec![b'x'; 15]);
        assert_eq!(
            prefix_lengths_agree(&suffix_stream_page, 5),
            accepted,
            "{width}"
        );
    }
}

#[test]
fn a_last_block_may_declare_widths_for_miniblocks_it_does_not_use() {
    let data = constant_stream(0, 5, [1, 64, 64, 64]);
    assert!(well_formed(&data, 64, 5));
    assert_eq!(drain(&data, 64, 5).unwrap(), vec![0; 5]);
}

#[test]
fn prefix_lengths_that_all_exceed_the_previous_value_are_refused() {
    for count in [2usize, 3, 64, 1_000] {
        let mut prefixes = vec![1_000_000i64; count];
        prefixes[0] = 0;
        let suffixes = vec![3i64; count];
        let page = byte_array_page(&prefixes, &suffixes, 3 * count);
        assert!(!prefix_lengths_agree(&page, count as u64), "{count}");
    }
}

#[test]
fn the_widest_delta_byte_array_value_is_the_longest_prefix_plus_suffix() {
    assert_eq!(
        widest_prefixed_value(&byte_array_page(&[], &[], 0), 0),
        Some(0)
    );
    assert_eq!(
        widest_prefixed_value(&byte_array_page(&[0, 5, 5, 3], &[6, 1, 2, 4], 13), 4),
        Some(7)
    );
    assert_eq!(
        widest_prefixed_value(&byte_array_page(&[0, 6, 6, 6], &[6, 0, 0, 0], 6), 4),
        Some(6)
    );
}

fn suffix_lengths_agree(data: &[u8], max_values: u64) -> bool {
    widest_suffix_length(data, max_values).is_some()
}
