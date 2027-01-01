use super::support::*;
use super::*;

const PADDING: usize = 100_000;

fn filler_streams(first: u32, count: u32, padding: usize) -> Vec<u8> {
    let mut objects = Vec::new();
    for number in first..first + count {
        let header = format!("{} 0 ", 1000 + number);
        let mut data = format!("{header}<< >>").into_bytes();
        data.resize(data.len() + padding, b' ');
        objects.extend_from_slice(&framed_object_stream(
            number,
            &format!("/Type /ObjStm /N 1 /First {}", header.len()),
            &data,
            true,
        ));
    }
    objects
}

fn hostile(count: u32) -> Vec<u8> {
    let mut data = b"%PDF-1.5\n".to_vec();
    data.extend_from_slice(&content_stream_object(4, "Hello"));
    data.extend_from_slice(&filler_streams(10, count, PADDING));
    data.extend_from_slice(b"startxref\n0\n%%EOF\n");
    data
}

fn limit_in(detail: &str) -> u64 {
    let after = detail.split("above the ").nth(1).expect("limit sentence");
    after
        .split(' ')
        .next()
        .unwrap()
        .parse()
        .expect("limit number")
}

#[test]
fn inflated_object_stream_bytes_stay_within_8_times_the_file_plus_one_mebibyte() {
    for scale in [1u32, 4, 16] {
        let data = hostile(60 * scale);
        let error = refused(&data);
        assert_eq!(error.code(), SafetyCode::LimitExceeded, "scale {scale}");
        let allowance = 8 * data.len() as u64 + 1024 * 1024;
        assert!(
            limit_in(error.detail()) <= allowance,
            "scale {scale}: {}",
            error.detail()
        );
    }
}

#[test]
fn many_object_streams_inside_the_allowance_still_convert() {
    let mut objects = object_stream(OBJECT_STREAM, &tree_members(), true);
    objects.extend_from_slice(&filler_streams(100, 40, 2_000));
    let data = assemble(
        "Hello",
        &objects,
        &xref_entries(&tree_compressed()),
        true,
        "",
    );
    document_text(&data, &ProcessingLimits::default()).expect("converts");
}

const MIB: usize = 1024 * 1024;

fn chunked_members(first: u32, padding: usize) -> Vec<(u32, String)> {
    let mut members = Vec::new();
    let mut left = padding;
    let mut number = first;
    while left > 0 {
        let chunk = left.min(200_000);
        members.push((number, format!("<< >>{}", " ".repeat(chunk))));
        left -= chunk;
        number += 1;
    }
    members
}

fn padded_file(padding: usize) -> (Vec<u8>, usize) {
    let members = chunked_members(1000, padding);
    let (_, data) = pack(&members);
    let stream = framed_object_stream(
        OBJECT_STREAM,
        &format!(
            "/Type /ObjStm /N {} /First {}",
            members.len(),
            pack(&members).0
        ),
        &data,
        true,
    );
    let mut objects = object_stream(9, &tree_members(), false);
    objects.extend_from_slice(&stream);
    let file = assemble("Hello", &objects, &xref_entries(&[]), false, "");
    let inflated = data.len() + pack(&tree_members()).1.len();
    (file, inflated)
}

#[test]
fn the_allowance_is_eight_times_the_file_plus_one_mebibyte() {
    let converts = |padding: usize| {
        let (file, _) = padded_file(padding);
        parse_pdf(&file, &ProcessingLimits::default(), &WorkControl::default()).is_ok()
    };
    let (mut low, mut high) = (0usize, 3 * MIB);
    while low + 1 < high {
        let middle = (low + high) / 2;
        if converts(middle) {
            low = middle;
        } else {
            high = middle;
        }
    }
    let (file, inflated) = padded_file(low);
    let allowance = 8 * file.len() + MIB;
    assert!(
        inflated <= allowance && inflated + 64 >= allowance,
        "{inflated} {allowance}"
    );
}

fn random_digits(mut seed: u64, length: usize) -> String {
    let mut text = String::with_capacity(length + 8);
    while text.len() < length {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        text.push_str(&format!("{} ", seed % 1000));
    }
    text.truncate(length);
    text
}

fn ceiling_members(last: usize) -> Vec<(u32, String)> {
    let mut members: Vec<(u32, String)> = (0..60u32)
        .map(|index| {
            (
                2000 + index,
                format!("[{}]", random_digits(u64::from(index) + 7, 235_000)),
            )
        })
        .collect();
    for index in 0..77u32 {
        members.push((3000 + index, format!("<< >>{}", " ".repeat(250_000))));
    }
    members.push((4000, format!("<< >>{}", " ".repeat(last))));
    members
}

fn groups(members: Vec<(u32, String)>) -> Vec<Vec<(u32, String)>> {
    let mut groups: Vec<Vec<(u32, String)>> = vec![Vec::new()];
    let mut size = 0usize;
    for member in members {
        if size + member.1.len() > 15_500_000 {
            groups.push(Vec::new());
            size = 0;
        }
        size += member.1.len();
        groups.last_mut().expect("a group").push(member);
    }
    groups
}

fn inflated_of(last: usize) -> usize {
    groups(ceiling_members(last))
        .iter()
        .map(|group| pack(group).1.len())
        .sum::<usize>()
        + pack(&tree_members()).1.len()
}

fn ceiling_file(excess: usize) -> (Vec<u8>, usize) {
    let target = 32 * MIB + excess;
    let mut last = 100_000usize;
    for _ in 0..4 {
        let total = inflated_of(last);
        last = last
            .checked_add_signed(target as isize - total as isize)
            .expect("padding");
    }
    let mut objects = object_stream(9, &tree_members(), false);
    for (index, group) in groups(ceiling_members(last)).iter().enumerate() {
        objects.extend_from_slice(&framed_object_stream(
            OBJECT_STREAM + index as u32 * 20 + 1000,
            &format!("/Type /ObjStm /N {} /First {}", group.len(), pack(group).0),
            &pack(group).1,
            true,
        ));
    }
    (
        assemble("Hello", &objects, &xref_entries(&[]), false, ""),
        inflated_of(last),
    )
}

#[test]
fn the_allowance_stops_at_thirty_two_mebibytes_however_large_the_file() {
    let (file, inflated) = ceiling_file(0);
    assert_eq!(inflated, 32 * MIB);
    assert!(8 * file.len() + MIB > 32 * MIB, "{}", file.len());
    parse_pdf(&file, &ProcessingLimits::default(), &WorkControl::default())
        .expect("exactly at the ceiling");
    let (file, inflated) = ceiling_file(1);
    assert_eq!(inflated, 32 * MIB + 1);
    let error = refused(&file);
    assert_eq!(error.code(), SafetyCode::LimitExceeded);
    assert!(
        error.detail().contains("decoded stream bytes"),
        "{}",
        error.detail()
    );
}
