use std::io::BufReader;

use super::{next_bounded_line, BoundedLine};

const LIMIT: usize = 8;

fn outcome(input: &[u8], capacity: usize) -> Result<Vec<String>, usize> {
    let mut reader = BufReader::with_capacity(capacity, input);
    let mut buf = Vec::new();
    let mut lines = Vec::new();
    loop {
        match next_bounded_line(&mut reader, LIMIT, &mut buf).unwrap() {
            BoundedLine::Line(line) | BoundedLine::Unterminated(line) => {
                lines.push(line.to_owned())
            }
            BoundedLine::TooLong => return Err(lines.len() + 1),
            BoundedLine::Eof => return Ok(lines),
        }
    }
}

#[test]
fn a_carriage_return_is_never_counted_whatever_the_buffer_size() {
    let exact = "x".repeat(LIMIT);
    let over = "x".repeat(LIMIT + 1);
    for capacity in 1..=(LIMIT + 4) {
        for terminator in ["\n", "\r\n", ""] {
            assert_eq!(
                outcome(format!("{exact}{terminator}").as_bytes(), capacity),
                Ok(vec![exact.clone()]),
                "capacity={capacity} terminator={terminator:?}"
            );
            assert_eq!(
                outcome(format!("a\n{over}{terminator}").as_bytes(), capacity),
                Err(2),
                "capacity={capacity} terminator={terminator:?}"
            );
        }
        assert_eq!(
            outcome(format!("{exact}\r\n{exact}\r\n").as_bytes(), capacity),
            Ok(vec![exact.clone(), exact.clone()]),
            "capacity={capacity}"
        );
        assert_eq!(
            outcome(format!("{exact}\r").as_bytes(), capacity),
            Err(1),
            "capacity={capacity}"
        );
        assert_eq!(
            outcome(format!("{exact}\rx\n").as_bytes(), capacity),
            Err(1),
            "capacity={capacity}"
        );
    }
}
