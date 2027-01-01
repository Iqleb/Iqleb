use std::path::Path;

pub fn made_by_hosts(zip: &Path) -> Vec<u8> {
    let bytes = std::fs::read(zip).expect("ZIP bytes");
    let end = bytes
        .windows(4)
        .rposition(|window| window == b"PK\x05\x06")
        .expect("end of central directory");
    let short = |at: usize| usize::from(u16::from_le_bytes([bytes[at], bytes[at + 1]]));
    let entries = short(end + 10);
    let mut at = u32::from_le_bytes(bytes[end + 16..end + 20].try_into().unwrap()) as usize;
    let mut hosts = Vec::new();
    for _ in 0..entries {
        assert_eq!(&bytes[at..at + 4], b"PK\x01\x02");
        hosts.push(bytes[at + 5]);
        at += 46 + short(at + 28) + short(at + 30) + short(at + 32);
    }
    assert!(!hosts.is_empty());
    hosts
}

pub fn assert_every_entry_names_the_unix_host(zip: &Path) {
    let hosts = made_by_hosts(zip);
    assert!(hosts.iter().all(|host| *host == 3), "{hosts:?}");
}
