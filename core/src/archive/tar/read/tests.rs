use super::*;

fn record(name: &str, value: &str) -> Vec<u8> {
    let body = format!(" {name}={value}\n");
    let mut len = body.len() + 1;
    while len != body.len() + len.to_string().len() {
        len = body.len() + len.to_string().len();
    }
    format!("{len}{body}").into_bytes()
}

fn stored(name: &str, value: &str, records: usize, headers: usize) -> Pax {
    let data = record(name, value).repeat(records);
    let mut pax = Pax::default();
    for _ in 0..headers {
        parse_pax(&data, &mut pax).unwrap();
    }
    pax
}

#[test]
fn attributes_kept_from_repeated_headers_stop_at_the_limit() {
    for (name, value) in [
        ("SCHILY.xattr.user.a", "0123456789"),
        ("SCHILY.xattr.", ""),
        ("LIBARCHIVE.xattr.user.a", "MDEy"),
        ("LIBARCHIVE.xattr.", ""),
    ] {
        for headers in [1, 8] {
            let pax = stored(name, value, 40_000, 2 * headers);
            assert!(pax.xattrs.held > MAX_XATTR_BYTES, "{name}");
            let kept: usize = pax
                .xattrs
                .items
                .iter()
                .map(|(key, value)| (key.len() + value.len()).max(1))
                .sum();
            assert!(kept <= MAX_XATTR_BYTES, "{name}: {kept}");
        }
    }
}

#[test]
fn attributes_up_to_the_limit_are_kept_and_one_byte_more_is_too_large() {
    let value = "v".repeat(1023);
    let full = stored("SCHILY.xattr.a", &value, 16, 4);
    assert_eq!(full.xattrs.held, MAX_XATTR_BYTES);
    assert_eq!(full.xattrs.items.len(), 64);
    let mut more = full.clone();
    parse_pax(&record("SCHILY.xattr.a", ""), &mut more).unwrap();
    assert!(more.xattrs.held > MAX_XATTR_BYTES);
    assert_eq!(more.xattrs.items.len(), 64);
    assert!(full.merged(more).xattrs.held > MAX_XATTR_BYTES);
}

#[test]
fn global_and_local_attributes_share_one_limit() {
    let value = "v".repeat(1023);
    let half = stored("SCHILY.xattr.a", &value, 32, 1);
    let both = half.merged(half.clone());
    assert_eq!(both.xattrs.items.len(), 64);
    assert_eq!(both.xattrs.held, MAX_XATTR_BYTES);
    assert!(both.merged(half).xattrs.held > MAX_XATTR_BYTES);
}

#[test]
fn a_second_spelling_of_the_attributes_does_not_count_towards_the_limit() {
    let mut data = record("SCHILY.xattr.a", &"v".repeat(40_000));
    data.extend(record("LIBARCHIVE.xattr.a", &"MDEy".repeat(10_000)));
    let mut pax = Pax::default();
    parse_pax(&data, &mut pax).unwrap();
    assert_eq!(pax.xattrs.held, 30_001);
    assert_eq!(pax.xattrs.items.len(), 1);
}

#[test]
fn attributes_over_the_limit_stay_over_it_when_merged() {
    let over = stored("SCHILY.xattr.a", &"v".repeat(MAX_XATTR_BYTES), 1, 1);
    assert!(over.xattrs.items.is_empty());
    assert!(Pax::default().merged(over).xattrs.held > MAX_XATTR_BYTES);
}
