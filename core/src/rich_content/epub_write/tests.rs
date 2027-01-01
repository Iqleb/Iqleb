use super::digest::{identifier, Sha256};

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn sha256(input: &[u8]) -> String {
    let mut digest = Sha256::new();
    digest.update(input);
    hex(&digest.finish())
}

#[test]
fn sha256_matches_the_published_vectors() {
    assert_eq!(
        sha256(b""),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(
        sha256(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(
        sha256(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
        "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
    );
}

#[test]
fn sha256_is_independent_of_update_boundaries() {
    let input: Vec<u8> = (0..=255u8).cycle().take(1_000).collect();
    let mut split = Sha256::new();
    for chunk in input.chunks(7) {
        split.update(chunk);
    }
    assert_eq!(hex(&split.finish()), sha256(&input));
    let mut million = Sha256::new();
    for _ in 0..1_000 {
        million.update(&[b'a'; 1_000]);
    }
    assert_eq!(
        hex(&million.finish()),
        "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0"
    );
}

#[test]
fn the_identifier_is_a_version_five_style_uuid_urn() {
    let mut digest = Sha256::new();
    digest.update(b"abc");
    assert_eq!(
        identifier(&digest.finish()),
        "urn:uuid:ba7816bf-8f01-5fea-8141-40de5dae2223"
    );
}
