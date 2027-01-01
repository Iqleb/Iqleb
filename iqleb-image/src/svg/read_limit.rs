use std::f64::consts::TAU;

use usvg::roxmltree::Document;

use super::MAX_SVG_WORK_SECONDS;
use crate::ImageError;

const SVG_NAMESPACE: &str = "http://www.w3.org/2000/svg";
const ERROR_PER_RADIUS: f64 = 1.1163 / 0.1;
const LEAST_PIECE_ERROR: f64 = 3.999_999;
const LEAST_RADIUS: f64 = 1e-5;
const PIECE_PAIR_NS: u64 = 3;
const MAX_ARC_PIECES: u64 = 128;

type Point = (f64, f64);

pub(super) fn check(document: &Document, source: &str, budget_ns: u64) -> Result<(), ImageError> {
    let mut work_ns = 0u64;
    for node in document.descendants() {
        if node.tag_name().name() != "path" || node.tag_name().namespace() != Some(SVG_NAMESPACE) {
            continue;
        }
        for attribute in node.attributes().filter(|a| a.name() == "d") {
            count_steps(attribute.value(), |pieces| {
                let cost = match pieces {
                    0..=MAX_ARC_PIECES => pieces * pieces * PIECE_PAIR_NS,
                    _ => u64::MAX,
                };
                work_ns = work_ns.saturating_add(cost);
            });
        }
    }
    if work_ns <= budget_ns {
        return Ok(());
    }
    Err(too_much_work(source))
}

pub(super) fn too_much_work(source: &str) -> ImageError {
    ImageError::UnsupportedSvg {
        path: source.to_string(),
        reason: format!(
            "reading it would take longer than the {MAX_SVG_WORK_SECONDS} second limit; \
             simplify it"
        ),
    }
}

fn number_length(text: &[u8]) -> usize {
    let digits = |from: usize| {
        from + text[from..]
            .iter()
            .take_while(|byte| byte.is_ascii_digit())
            .count()
    };
    let sign = |at: usize| at + usize::from(matches!(text.get(at), Some(b'+' | b'-')));
    let mut end = digits(sign(0));
    if text.get(end) == Some(&b'.') {
        end = digits(end + 1);
    }
    if matches!(text.get(end), Some(b'e' | b'E')) && !matches!(text.get(end + 1), Some(b'm' | b'x'))
    {
        end = digits(sign(end + 1));
    }
    end
}

pub(super) fn numbers(text: &str) -> u64 {
    let text = text.as_bytes();
    let (mut at, mut count) = (0, 0);
    while at < text.len() {
        let length = match text[at] {
            b' ' | b'\t' | b'\n' | b'\r' | b',' => 1,
            _ => {
                count += 1;
                number_length(&text[at..])
            }
        };
        if length == 0 {
            return count - 1;
        }
        at += length;
    }
    count
}

pub(super) fn count_steps(data: &str, mut visit: impl FnMut(u64)) {
    segments(data, |_, pieces| {
        if let Some(pieces) = pieces {
            visit(pieces);
        }
    });
}

pub(super) fn segments(data: &str, mut visit: impl FnMut(u8, Option<u64>)) {
    let text = data.as_bytes();
    let (mut command, mut values, mut filled) = (0u8, [0f64; 7], 0);
    let (mut start, mut current): (Point, Point) = ((0.0, 0.0), (0.0, 0.0));
    let (mut owed, mut comma) = (false, false);
    let mut at = 0;
    while at < text.len() {
        let byte = text[at];
        if matches!(byte, b' ' | b'\t' | b'\n' | b'\r') {
            at += 1;
            continue;
        }
        if byte == b',' {
            if !comma {
                return;
            }
            comma = false;
            at += 1;
            continue;
        }
        if byte.is_ascii_alphabetic() {
            let known = b"MZLHVCSQTA".contains(&byte.to_ascii_uppercase());
            let unmoved = command == 0 && !byte.eq_ignore_ascii_case(&b'M');
            if filled != 0 || owed || !known || unmoved {
                return;
            }
            command = byte;
            comma = false;
            owed = !command.eq_ignore_ascii_case(&b'Z');
            if !owed {
                visit(b'Z', None);
                current = start;
            }
            at += 1;
            continue;
        }
        let kind = command.to_ascii_uppercase();
        let flag = kind == b'A' && matches!(filled, 3 | 4);
        let length = if flag {
            usize::from(matches!(byte, b'0' | b'1'))
        } else {
            number_length(&text[at..])
        };
        let Some(value) = data
            .get(at..at + length)
            .and_then(|number| number.parse::<f64>().ok())
            .filter(|number| number.is_finite())
        else {
            return;
        };
        at += length;
        comma = !flag;
        if flag && text.get(at) == Some(&b',') {
            at += 1;
        }
        values[filled] = value;
        filled += 1;
        let arity = match kind {
            b'H' | b'V' => 1,
            b'M' | b'L' | b'T' => 2,
            b'S' | b'Q' => 4,
            b'C' => 6,
            b'A' => 7,
            _ => return,
        };
        if filled < arity {
            continue;
        }
        (filled, owed) = (0, false);
        let relative = command.is_ascii_lowercase();
        let base = if relative { current } else { (0.0, 0.0) };
        let end = match kind {
            b'H' => (base.0 + values[0], current.1),
            b'V' => (current.0, base.1 + values[0]),
            _ => (base.0 + values[arity - 2], base.1 + values[arity - 1]),
        };
        let steps = (kind == b'A').then(|| pieces(current, end, &values));
        visit(kind, steps.flatten());
        if kind == b'M' {
            start = end;
            command = if relative { b'l' } else { b'L' };
        }
        current = end;
    }
}

fn pieces(from: Point, to: Point, values: &[f64; 7]) -> Option<u64> {
    let [rx, ry, rotation, large, ..] = *values;
    let (rx, ry) = (rx.abs(), ry.abs());
    if rx <= LEAST_RADIUS || ry <= LEAST_RADIUS || from == to {
        return None;
    }
    let (sin, cos) = (rotation.to_radians() % TAU).sin_cos();
    let (half_x, half_y) = ((from.0 - to.0) * 0.5, (from.1 - to.1) * 0.5);
    let across = (cos * half_x + sin * half_y) / rx;
    let down = (cos * half_y - sin * half_x) / ry;
    let reach = across.hypot(down);
    let radius = rx.max(ry) * reach.max(1.0);
    let minor = 2.0 * reach.min(1.0).asin();
    let sweep = if large == 0.0 { minor } else { TAU - minor };
    let per_turn = (ERROR_PER_RADIUS * radius)
        .powf(1.0 / 6.0)
        .max(LEAST_PIECE_ERROR);
    Some((per_turn * sweep / TAU).ceil() as u64)
}
