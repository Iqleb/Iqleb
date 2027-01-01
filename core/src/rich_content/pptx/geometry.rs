use super::*;

fn coordinates<const COUNT: usize>(node: &Node) -> Option<[(f64, f64); COUNT]> {
    let mut points = node.all("pt");
    let mut read = || {
        let point = points.next()?;
        Some((point.int("x")? as f64, point.int("y")? as f64))
    };
    let mut output = [(0.0, 0.0); COUNT];
    for slot in &mut output {
        *slot = read()?;
    }
    Some(output)
}

fn rounded((x, y): (f64, f64)) -> Option<PathPoint> {
    let limit = f64::from(MAX_PATH_COORDINATE);
    let (x, y) = (x.round(), y.round());
    (x.abs() <= limit && y.abs() <= limit).then_some(PathPoint {
        x: x as i32,
        y: y as i32,
    })
}

fn extent(path: &Node, name: &str) -> Option<u32> {
    u32::try_from(path.int(name)?)
        .ok()
        .filter(|value| (1..=MAX_PATH_EXTENT).contains(value))
}

pub(super) fn custom_path(geometry: &Node) -> Option<ShapePath> {
    let path = geometry.path(&["pathLst", "path"])?;
    let mut commands = Vec::new();
    let mut points = 0usize;
    let mut current = (0.0, 0.0);
    let mut start = (0.0, 0.0);
    for node in path.elements() {
        let command = match node.name.as_str() {
            "moveTo" => {
                [current] = coordinates(node)?;
                start = current;
                points += 1;
                PathCommand::Move(rounded(current)?)
            }
            "lnTo" => {
                [current] = coordinates(node)?;
                points += 1;
                PathCommand::Line(rounded(current)?)
            }
            "cubicBezTo" => {
                let [a, b, to] = coordinates(node)?;
                current = to;
                points += 3;
                PathCommand::Cubic(rounded(a)?, rounded(b)?, rounded(to)?)
            }
            "quadBezTo" => {
                let [control, to] = coordinates(node)?;
                let raise = |from: f64, control: f64| from + 2.0 * (control - from) / 3.0;
                let a = (raise(current.0, control.0), raise(current.1, control.1));
                let b = (raise(to.0, control.0), raise(to.1, control.1));
                current = to;
                points += 3;
                PathCommand::Cubic(rounded(a)?, rounded(b)?, rounded(to)?)
            }
            "close" => {
                current = start;
                PathCommand::Close
            }
            _ => return None,
        };
        if commands.len() >= MAX_PATH_COMMANDS || points > MAX_PATH_POINTS {
            return None;
        }
        commands.push(command);
    }
    let path = ShapePath {
        width: extent(path, "w")?,
        height: extent(path, "h")?,
        commands,
    };
    path.in_range().then_some(path)
}
