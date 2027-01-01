use super::*;

fn number(value: usize) -> Vec<u8> {
    let mut out = vec![0xff];
    out.extend_from_slice(&(value as u64).to_le_bytes());
    out
}

fn archive(folders: usize, streams: usize) -> Vec<u8> {
    let mut out = vec![0x04, 0x06, 0x00];
    out.extend(number(folders));
    out.push(0x09);
    out.extend(vec![0; folders]);
    out.extend([0x00, 0x07, 0x0b]);
    out.extend(number(folders));
    out.push(0x00);
    out.extend([1, 1, 0].repeat(folders));
    out.push(0x0c);
    out.extend(vec![0; folders]);
    out.extend([0x00, 0x08, 0x0d]);
    for _ in 0..folders {
        out.extend(number(streams));
    }
    if streams > 1 {
        out.push(0x09);
        out.extend(vec![0; folders * (streams - 1)]);
    }
    out.extend([0x00, 0x00, 0x05]);
    out.extend(number(folders * streams));
    out.push(0x11);
    out.extend(number(1 + 4 * folders * streams));
    out.push(0x00);
    out.extend([b'a', 0, 0, 0].repeat(folders * streams));
    out.extend([0x00, 0x00]);
    out
}

fn parse(header: &[u8], limit: usize) -> (Result<Parsed, ReadError>, usize) {
    let held = Held {
        limit,
        ..Held::default()
    };
    let mut bytes = Bytes::charged(header, held);
    let parsed = read_header(&mut bytes, 0, u64::MAX);
    (parsed, bytes.held.bytes)
}

fn charge(folders: usize, streams: usize) -> usize {
    let files = folders * streams;
    folders * (PACK_BYTES + FOLDER_BYTES)
        + files * (STREAM_BYTES + FILE_BYTES)
        + 4 * files * NAME_GROWTH
}

#[test]
fn the_charge_grows_in_step_with_folders_and_streams() {
    for (folders, streams) in [(100, 1), (800, 1), (1, 100), (1, 800)] {
        let (parsed, held) = parse(&archive(folders, streams), usize::MAX);
        assert_eq!(parsed.unwrap().files.len(), folders * streams);
        assert_eq!(held, charge(folders, streams), "{folders} {streams}");
    }
}

#[test]
fn a_header_that_fills_the_budget_is_read_and_one_byte_less_is_refused() {
    for (folders, streams) in [(100, 1), (1, 100)] {
        let header = archive(folders, streams);
        let bytes = charge(folders, streams);
        assert!(parse(&header, bytes).0.is_ok());
        assert!(matches!(
            parse(&header, bytes - 1).0,
            Err(ReadError::Refused(Refusal::Memory { budget, .. })) if budget == bytes - 1
        ));
    }
}

#[test]
fn a_table_over_the_budget_is_refused_before_it_is_read() {
    let mut unread = vec![0x04, 0x06, 0x00];
    unread.extend(number(100));
    unread.push(0x09);
    unread.extend(vec![0xff; 100]);
    assert!(matches!(
        parse(&unread, 100 * PACK_BYTES - 1).0,
        Err(ReadError::Refused(Refusal::Memory { .. }))
    ));
    let mut folders = vec![0x04, 0x07, 0x0b];
    folders.extend(number(100));
    folders.extend(vec![0; 101]);
    assert!(matches!(
        parse(&folders, 100 * FOLDER_BYTES - 1).0,
        Err(ReadError::Refused(Refusal::Memory { .. }))
    ));
    let mut files = vec![0x05];
    files.extend(number(100));
    files.extend(vec![0xff; 100]);
    assert!(matches!(
        parse(&files, 100 * FILE_BYTES - 1).0,
        Err(ReadError::Refused(Refusal::Memory { .. }))
    ));
}
