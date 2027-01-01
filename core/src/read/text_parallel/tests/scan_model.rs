use super::support::*;
use super::*;

fn reference_record_ends(
    content: &[u8],
    targets: &[u64],
    delimiter: u8,
    start: usize,
) -> Option<Vec<(u64, usize)>> {
    let (mut in_quotes, mut field_start, mut has_content) = (false, true, false);
    let (mut records, mut next, mut ends) = (0usize, 0usize, Vec::new());
    let mut i = start;
    while i < content.len() && next < targets.len() {
        let byte = content[i];
        i += 1;
        if in_quotes {
            if byte == b'"' {
                if content.get(i) == Some(&b'"') {
                    i += 1;
                } else {
                    in_quotes = false;
                }
            }
        } else if byte == delimiter {
            (field_start, has_content) = (true, true);
        } else if byte == b'"' {
            (in_quotes, field_start, has_content) = (field_start, false, true);
        } else if byte == b'\n' || byte == b'\r' {
            if has_content {
                records += 1;
                while next < targets.len() && i as u64 >= targets[next] {
                    ends.push((i as u64, records));
                    next += 1;
                }
                (field_start, has_content) = (true, false);
            }
        } else {
            (field_start, has_content) = (false, true);
        }
    }
    (next == targets.len() && !in_quotes).then_some(ends)
}

fn assert_scan_matches_reference(content: &[u8], delimiter: u8, start: usize) {
    let targets: Vec<u64> = (1..=content.len() as u64).collect();
    assert_eq!(
        ends(content, &targets, Some(delimiter), start as u64),
        reference_record_ends(content, &targets, delimiter, start),
        "{:?}",
        String::from_utf8_lossy(&content[content.len().saturating_sub(48)..])
    );
}

#[test]
fn csv_scan_matches_a_byte_by_byte_quote_model() {
    let mut state = 0x2545_f491_4f6c_dd1du64;
    for delimiter in *b",\t|;" {
        let alphabet = [b'a', b' ', delimiter, b'"', b'\n', b'\r'];
        for _ in 0..400 {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            let len = 1 + (state % 40) as usize;
            let content: Vec<u8> = (0..len)
                .map(|i| alphabet[((state >> (i % 58)) as usize + i * 7) % alphabet.len()])
                .collect();
            assert_scan_matches_reference(&content, delimiter, 0);
            assert_scan_matches_reference(&content, delimiter, 1.min(len - 1));
        }
    }
}

#[test]
fn csv_scan_quote_edges_match_the_model_across_scan_buffer_edges() {
    let tails: [&[u8]; 10] = [
        b",\"a\nb\",c\n1,2\n",
        b"\"\"\"\",x\r\n1,2\r\n",
        b",\"\"\"\n\"\"\",z\n1,2\n",
        b"\r\n\r\n,\"q\"\r\n1,2\n",
        b"\"x\"y\",\n1,2\n",
        b"a\"b\nc,\"d\re\"\r1,2\n",
        b",,\n\n\",\"\n1,2\n",
        b"\"\n",
        b"x,\"",
        b"\"\"\n1,2\n",
    ];
    for tail in tails {
        for back in 0..tail.len() + 2 {
            for lead in [&b""[..], b"\n", b",", b"\"", b"\"\"", b"\r"] {
                let mut content = vec![b'x'; SCAN_BUFFER_BYTES.saturating_sub(back)];
                content.extend_from_slice(lead);
                content.extend_from_slice(tail);
                let targets = [SCAN_BUFFER_BYTES as u64 - 4, content.len() as u64 - 1];
                assert_eq!(
                    ends(&content, &targets, Some(b','), 0),
                    reference_record_ends(&content, &targets, b',', 0),
                    "back {back} lead {lead:?} tail {:?}",
                    String::from_utf8_lossy(tail)
                );
            }
        }
    }
    let mut long_quoted = b"id,note\n1,\"".to_vec();
    for i in 0..3 * SCAN_BUFFER_BYTES / 16 {
        long_quoted.extend_from_slice(if i % 5 == 0 {
            b"a,\"\"b\r\nc\n\"\"\"\"d,,"
        } else {
            b"0123456789,\r\n,\"\""
        });
    }
    long_quoted.extend_from_slice(b"\"\n2,ok\n");
    let targets: Vec<u64> = (1..=long_quoted.len() as u64)
        .step_by(4093)
        .chain([long_quoted.len() as u64])
        .collect();
    let ends = ends(&long_quoted, &targets, Some(b','), 0);
    assert_eq!(ends, reference_record_ends(&long_quoted, &targets, b',', 0));
    assert_eq!(ends.unwrap().last(), Some(&(long_quoted.len() as u64, 3)));
}

#[test]
fn an_escaped_quote_pair_ending_a_scan_buffer_keeps_the_field_quoted() {
    let mut content = vec![b'x'; SCAN_BUFFER_BYTES - 4];
    content.extend_from_slice(b",\"\"\"a\nb\",c\n1,2\n");
    assert_eq!(
        ends(&content, &[SCAN_BUFFER_BYTES as u64], Some(b','), 0),
        Some(vec![(content.len() as u64 - 4, 1)])
    );
}
