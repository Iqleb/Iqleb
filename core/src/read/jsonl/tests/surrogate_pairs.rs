use std::io::{BufReader, Read};

use super::super::surrogate_pairs::SurrogatePairs;

fn rewritten(input: &[u8], chunk: usize) -> Vec<u8> {
    let mut reader = SurrogatePairs::new(BufReader::with_capacity(chunk, input));
    let mut out = Vec::new();
    reader.read_to_end(&mut out).unwrap();
    out
}

#[test]
fn surrogate_pairs_are_rewritten_whatever_the_read_size() {
    let input =
        br#"a\ud842\udfb7b\\ud842\udfb7c\\\uD83D\uDE00\ud800x\udc00\ud842\ud842\udfb7\u0041\"#;
    let expected = format!(
        r#"a{}b\\ud842\udfb7c\\{}\ud800x\udc00\ud842{}\u0041\"#,
        '\u{20BB7}', '\u{1F600}', '\u{20BB7}'
    );
    for chunk in 1..=24 {
        assert_eq!(
            String::from_utf8(rewritten(input, chunk)).unwrap(),
            expected,
            "chunk {chunk}"
        );
    }
}
