use super::super::{
    PathCommand, PathPoint, ShapePath, MAX_PATH_COMMANDS, MAX_PATH_COORDINATE, MAX_PATH_EXTENT,
    MAX_PATH_POINTS,
};
use super::tree::Node;

struct Scanner<'a> {
    rest: &'a str,
}

impl<'a> Scanner<'a> {
    fn skip_separators(&mut self) {
        self.rest = self
            .rest
            .trim_start_matches(|character: char| character.is_whitespace() || character == ',');
    }

    fn done(&mut self) -> bool {
        self.skip_separators();
        self.rest.is_empty()
    }

    fn letter(&mut self) -> Option<char> {
        self.skip_separators();
        let letter = self.rest.chars().next().filter(char::is_ascii_alphabetic)?;
        self.rest = &self.rest[1..];
        Some(letter)
    }

    fn number(&mut self) -> Option<f64> {
        self.skip_separators();
        let bytes = self.rest.as_bytes();
        let digits = |from: usize| {
            bytes[from..]
                .iter()
                .take_while(|b| b.is_ascii_digit())
                .count()
        };
        let mut end = usize::from(matches!(bytes.first(), Some(b'+' | b'-')));
        let whole = digits(end);
        end += whole;
        let mut fraction = 0;
        if bytes.get(end) == Some(&b'.') {
            fraction = digits(end + 1);
            end += 1 + fraction;
        }
        if whole + fraction == 0 {
            return None;
        }
        if matches!(bytes.get(end), Some(b'e' | b'E')) {
            let sign = usize::from(matches!(bytes.get(end + 1), Some(b'+' | b'-')));
            let exponent = digits(end + 1 + sign);
            if exponent > 0 {
                end += 1 + sign + exponent;
            }
        }
        let value: f64 = self.rest[..end]
            .parse()
            .ok()
            .filter(|v: &f64| v.is_finite())?;
        self.rest = &self.rest[end..];
        Some(value)
    }

    fn pair(&mut self) -> Option<(f64, f64)> {
        Some((self.number()?, self.number()?))
    }
}

struct Builder {
    origin: (f64, f64),
    commands: Vec<PathCommand>,
    points: usize,
    current: (f64, f64),
    start: (f64, f64),
    open: bool,
}

impl Builder {
    fn new(origin: (f64, f64)) -> Self {
        Self {
            origin,
            commands: Vec::new(),
            points: 0,
            current: origin,
            start: origin,
            open: false,
        }
    }

    fn point(&self, (x, y): (f64, f64)) -> Option<PathPoint> {
        let limit = f64::from(MAX_PATH_COORDINATE);
        let (x, y) = ((x - self.origin.0).round(), (y - self.origin.1).round());
        (x.abs() <= limit && y.abs() <= limit).then_some(PathPoint {
            x: x as i32,
            y: y as i32,
        })
    }

    fn push(&mut self, command: PathCommand, count: usize) -> Option<()> {
        self.points += count;
        if self.commands.len() >= MAX_PATH_COMMANDS || self.points > MAX_PATH_POINTS {
            return None;
        }
        self.commands.push(command);
        Some(())
    }

    fn move_to(&mut self, to: (f64, f64)) -> Option<()> {
        self.push(PathCommand::Move(self.point(to)?), 1)?;
        self.current = to;
        self.start = to;
        self.open = true;
        Some(())
    }

    fn line_to(&mut self, to: (f64, f64)) -> Option<()> {
        if !self.open {
            return None;
        }
        self.push(PathCommand::Line(self.point(to)?), 1)?;
        self.current = to;
        Some(())
    }

    fn cubic_to(&mut self, a: (f64, f64), b: (f64, f64), to: (f64, f64)) -> Option<()> {
        if !self.open {
            return None;
        }
        let command = PathCommand::Cubic(self.point(a)?, self.point(b)?, self.point(to)?);
        self.push(command, 3)?;
        self.current = to;
        Some(())
    }

    fn close(&mut self) -> Option<()> {
        if !self.open {
            return None;
        }
        self.push(PathCommand::Close, 0)?;
        self.current = self.start;
        self.open = false;
        Some(())
    }

    fn finish(self, width: u32, height: u32) -> Option<ShapePath> {
        let path = ShapePath {
            width,
            height,
            commands: self.commands,
        };
        path.in_range().then_some(path)
    }
}

fn view_box(node: &Node) -> Option<((f64, f64), u32, u32)> {
    let mut scanner = Scanner {
        rest: node.attr("svg:viewBox")?,
    };
    let (x, y) = scanner.pair()?;
    let (width, height) = scanner.pair()?;
    let extent = |value: f64| {
        let value = value.round();
        (1.0..=f64::from(MAX_PATH_EXTENT))
            .contains(&value)
            .then_some(value as u32)
    };
    Some(((x, y), extent(width)?, extent(height)?))
}

fn points(node: &Node, closed: bool) -> Option<ShapePath> {
    let (origin, width, height) = view_box(node)?;
    let mut scanner = Scanner {
        rest: node.attr("draw:points")?,
    };
    let mut builder = Builder::new(origin);
    let mut count = 0;
    while !scanner.done() {
        let to = scanner.pair()?;
        if count == 0 {
            builder.move_to(to)?;
        } else {
            builder.line_to(to)?;
        }
        count += 1;
    }
    if count < 2 {
        return None;
    }
    if closed {
        builder.close()?;
    }
    builder.finish(width, height)
}

fn commands(node: &Node, text: &str, svg: bool) -> Option<ShapePath> {
    let (origin, width, height) = view_box(node)?;
    let mut scanner = Scanner { rest: text };
    let mut builder = Builder::new(origin);
    let mut command = None;
    while !scanner.done() {
        if let Some(letter) = scanner.letter() {
            command = Some(letter);
            match letter {
                'Z' | 'z' => builder.close()?,
                'N' | 'F' | 'S' if !svg => {}
                'M' | 'L' | 'C' => {}
                'm' | 'l' | 'c' | 'H' | 'h' | 'V' | 'v' if svg => {}
                _ => return None,
            }
            continue;
        }
        let letter = command?;
        let relative = letter.is_ascii_lowercase();
        let (cx, cy) = builder.current;
        let shift = |(x, y): (f64, f64)| if relative { (cx + x, cy + y) } else { (x, y) };
        match letter.to_ascii_uppercase() {
            'M' => {
                builder.move_to(shift(scanner.pair()?))?;
                command = Some(if relative { 'l' } else { 'L' });
            }
            'L' => builder.line_to(shift(scanner.pair()?))?,
            'H' => {
                let x = scanner.number()?;
                builder.line_to((if relative { cx + x } else { x }, cy))?;
            }
            'V' => {
                let y = scanner.number()?;
                builder.line_to((cx, if relative { cy + y } else { y }))?;
            }
            'C' => {
                let (a, b, to) = (scanner.pair()?, scanner.pair()?, scanner.pair()?);
                builder.cubic_to(shift(a), shift(b), shift(to))?;
            }
            _ => return None,
        }
    }
    builder.finish(width, height)
}

pub(super) fn primitive(node: &Node) -> Option<ShapePath> {
    match node.name.as_str() {
        "draw:polygon" => points(node, true),
        "draw:polyline" => points(node, false),
        "draw:path" => commands(node, node.attr("svg:d")?, true),
        _ => None,
    }
}

pub(super) fn enhanced(geometry: &Node) -> Option<ShapePath> {
    commands(geometry, geometry.attr("draw:enhanced-path")?, false)
}
