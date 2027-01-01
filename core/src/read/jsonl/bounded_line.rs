use std::io::BufRead;

pub(super) enum BoundedLine<'a> {
    Line(&'a str),
    Unterminated(&'a str),
    TooLong,
    Eof,
}

pub(super) fn next_bounded_line<'a, R: BufRead>(
    reader: &mut R,
    limit: usize,
    out: &'a mut Vec<u8>,
) -> std::io::Result<BoundedLine<'a>> {
    out.clear();
    loop {
        let buf = reader.fill_buf()?;
        if buf.is_empty() {
            return if out.is_empty() {
                Ok(BoundedLine::Eof)
            } else if out.len() > limit {
                Ok(BoundedLine::TooLong)
            } else {
                finish_bounded_line(out).map(|line| match line {
                    BoundedLine::Line(text) => BoundedLine::Unterminated(text),
                    other => other,
                })
            };
        }
        match memchr::memchr(b'\n', buf) {
            Some(pos) => {
                let carriage_return = match pos {
                    0 => out.last(),
                    _ => buf.get(pos - 1),
                } == Some(&b'\r');
                if out.len().saturating_add(pos) - usize::from(carriage_return) > limit {
                    reader.consume(pos + 1);
                    return Ok(BoundedLine::TooLong);
                }
                out.extend_from_slice(&buf[..pos]);
                reader.consume(pos + 1);
                return finish_bounded_line(out);
            }
            None => {
                let n = buf.len();
                let carriage_return = buf.last() == Some(&b'\r');
                if out.len().saturating_add(n) > limit + usize::from(carriage_return) {
                    reader.consume(n);
                    return Ok(BoundedLine::TooLong);
                }
                out.extend_from_slice(buf);
                reader.consume(n);
            }
        }
    }
}

fn finish_bounded_line(bytes: &mut Vec<u8>) -> std::io::Result<BoundedLine<'_>> {
    if bytes.last() == Some(&b'\r') {
        bytes.pop();
    }
    std::str::from_utf8(bytes)
        .map(BoundedLine::Line)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
}
