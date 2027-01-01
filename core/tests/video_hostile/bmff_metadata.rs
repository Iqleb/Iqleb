use iqleb_core::video::Container;

use super::support::*;

fn tagged(key_bytes: usize, items: usize) -> Vec<u8> {
    let mut keys = be32(&[1, key_bytes as u32 + 8]);
    keys.extend(b"mdta");
    keys.extend(vec![b'k'; key_bytes]);
    let mut value = be32(&[1, 0]);
    value.push(b'v');
    let item = bx(&1_u32.to_be_bytes(), &bx(b"data", &value));
    let mut meta = full(b"hdlr", 0, 0, &[0; 20]);
    meta.extend(full(b"keys", 0, 0, &keys));
    meta.extend(bx(b"ilst", &item.repeat(items)));
    let mut mp4 = Mp4::samples(10, 100);
    mp4.extra_moov = bx(b"meta", &meta);
    mp4.build()
}

#[test]
fn tags_over_the_memory_budget_are_refused() {
    let limits = limited(|l| l.memory_bytes = Some(16 << 20));
    let accepted = convert_with(&tagged(1 << 16, 10), "mov", Container::Mkv, &limits);
    accepted.result.unwrap();
    let refused = convert_with(&tagged(1 << 16, 200), "mov", Container::Mkv, &limits);
    assert_refused_with(&refused, "video-needs-memory", "200 tags with a long name");
}

#[test]
fn tags_and_their_header_count_towards_the_peak() {
    let outcome = convert_bytes(&tagged(1 << 20, 1), "mov", Container::Mkv);
    let peak = outcome.result.unwrap().peak_memory_bytes;
    assert!(peak >= 8 << 20, "{peak}");
    assert!(peak < 9 << 20, "{peak}");
}
