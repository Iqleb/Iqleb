use tiny_skia::{PathSegment, Point};

use super::meter::{Meter, Stop, Surface};

const CHORDS: u8 = 8;
const MAX_ENTRIES: f64 = (1 << 22) as f64;
const EDGE_ROW_NS: u64 = 250;
const REORDER_NS: u64 = 40;
const SHIFTS_PER_POLL: u64 = 1 << 16;
const HAIRLINE_CHORD_NS: u64 = 100;
const HAIRLINE_STEP_NS: u64 = 4;

#[derive(Clone, Copy)]
struct Edge {
    top: Point,
    bottom: Point,
}

#[derive(Clone, Copy)]
struct Active {
    top: f32,
    bottom: f32,
    edge: Edge,
}

pub fn charge(
    path: &tiny_skia::Path,
    ts: tiny_skia::Transform,
    target: &Surface,
    meter: &mut Meter,
) -> Result<(), Stop> {
    if !reaches(path, ts, target, 0.0) {
        return Ok(());
    }
    let mut edges = edges(path, ts, target);
    let rows = rows(&edges);
    let touched: f64 = edges
        .iter()
        .map(|edge| f64::from(edge.bottom.y - edge.top.y).max(1.0))
        .sum();
    meter.charge((touched as u64).saturating_mul(EDGE_ROW_NS))?;
    let height = (rows / MAX_ENTRIES).ceil().max(1.0) as f32;
    charge_reorders(&mut edges, height, meter)
}

pub fn charge_hairline(
    path: &tiny_skia::Path,
    ts: tiny_skia::Transform,
    target: &Surface,
    meter: &mut Meter,
    pixel_ns: u64,
) -> Result<(), Stop> {
    let (right, bottom) = (target.width as f32 + 1.0, target.height as f32 + 1.0);
    let mut ns = 0u64;
    chords(path, ts, |a, b| {
        let seen = a.x.max(b.x) >= -1.0
            && a.x.min(b.x) <= right
            && a.y.max(b.y) >= -1.0
            && a.y.min(b.y) <= bottom;
        if seen {
            let across = a.x.clamp(-1.0, right) - b.x.clamp(-1.0, right);
            let down = a.y.clamp(-1.0, bottom) - b.y.clamp(-1.0, bottom);
            let steps = across.abs().max(down.abs()) as u64 + 2;
            let drawn = steps.saturating_mul(HAIRLINE_STEP_NS.saturating_mul(pixel_ns));
            ns = ns.saturating_add(drawn.saturating_add(HAIRLINE_CHORD_NS));
        }
    });
    let least = if reaches(path, ts, target, 2.0) {
        (rows(&edges(path, ts, target)) as u64).saturating_mul(EDGE_ROW_NS)
    } else {
        0
    };
    meter.charge(ns.max(least))
}

fn reaches(path: &tiny_skia::Path, ts: tiny_skia::Transform, target: &Surface, reach: f32) -> bool {
    let right = target.width as f32 + reach;
    let inside = |bounds: tiny_skia::Rect| bounds.left() < right && bounds.right() > -reach;
    path.bounds().transform(ts).is_some_and(inside)
}

fn rows(edges: &[Edge]) -> f64 {
    edges
        .iter()
        .map(|edge| f64::from(edge.bottom.y - edge.top.y))
        .sum()
}

fn edges(path: &tiny_skia::Path, ts: tiny_skia::Transform, target: &Surface) -> Vec<Edge> {
    let (width, height) = (target.width as f32, target.height as f32);
    let mut edges = Vec::new();
    chords(path, ts, |from, to| {
        let (top, bottom) = if from.y <= to.y {
            (from, to)
        } else {
            (to, from)
        };
        let at = |y: f32| {
            let t = (y - top.y) / (bottom.y - top.y);
            Point::from_xy((top.x + (bottom.x - top.x) * t).clamp(0.0, width), y)
        };
        let (first, last) = (top.y.max(0.0), bottom.y.min(height));
        if first < last {
            edges.push(Edge {
                top: at(first),
                bottom: at(last),
            });
        }
    });
    edges
}

fn chords(path: &tiny_skia::Path, ts: tiny_skia::Transform, mut visit: impl FnMut(Point, Point)) {
    let mut line = |mut from: Point, mut to: Point| {
        ts.map_point(&mut from);
        ts.map_point(&mut to);
        visit(from, to);
    };
    let (mut start, mut last) = (Point::zero(), Point::zero());
    for segment in path.segments() {
        match segment {
            PathSegment::MoveTo(point) => {
                line(last, start);
                (start, last) = (point, point);
            }
            PathSegment::LineTo(end) => {
                line(last, end);
                last = end;
            }
            PathSegment::QuadTo(a, end) => {
                let mut from = last;
                for step in 1..=CHORDS {
                    let t = f32::from(step) / f32::from(CHORDS);
                    let to = mix(mix(last, a, t), mix(a, end, t), t);
                    line(from, to);
                    from = to;
                }
                last = end;
            }
            PathSegment::CubicTo(a, b, end) => {
                let mut from = last;
                for step in 1..=CHORDS {
                    let t = f32::from(step) / f32::from(CHORDS);
                    let middle = mix(a, b, t);
                    let to = mix(
                        mix(mix(last, a, t), middle, t),
                        mix(middle, mix(b, end, t), t),
                        t,
                    );
                    line(from, to);
                    from = to;
                }
                last = end;
            }
            PathSegment::Close => {
                line(last, start);
                last = start;
            }
        }
    }
    line(last, start);
}

fn mix(a: Point, b: Point, t: f32) -> Point {
    Point::from_xy(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t)
}

fn by_position(a: &Active, b: &Active) -> std::cmp::Ordering {
    a.top.total_cmp(&b.top).then(a.bottom.total_cmp(&b.bottom))
}

fn charge_reorders(edges: &mut [Edge], height: f32, meter: &mut Meter) -> Result<(), Stop> {
    let first = |edge: &Edge| (edge.top.y / height) as u32;
    let end = |edge: &Edge| (edge.bottom.y / height).ceil() as u32;
    edges.sort_unstable_by(|a, b| a.top.y.total_cmp(&b.top.y));
    let mut waiting = edges.iter().copied().peekable();
    let (mut carried, mut starting, mut active) = (Vec::new(), Vec::new(), Vec::new());
    let mut band = 0;
    loop {
        if carried.is_empty() {
            match waiting.peek() {
                Some(edge) => band = first(edge),
                None => return Ok(()),
            }
        }
        let start = band as f32 * height;
        let place = |edge: Edge| {
            let (top, bottom) = (edge.top, edge.bottom);
            let x = |y: f32| top.x + (bottom.x - top.x) * (y - top.y) / (bottom.y - top.y);
            Active {
                top: x(top.y.max(start)),
                bottom: x(bottom.y.min(start + height)),
                edge,
            }
        };
        starting.clear();
        while let Some(edge) = waiting.next_if(|edge| first(edge) == band) {
            starting.push(place(edge));
        }
        starting.sort_unstable_by(by_position);

        active.clear();
        let mut new = starting.iter();
        let mut next = new.next();
        for edge in carried.drain(..).map(|held: Active| place(held.edge)) {
            while let Some(entry) = next.filter(|entry| by_position(entry, &edge).is_lt()) {
                active.push(*entry);
                next = new.next();
            }
            active.push(edge);
        }
        active.extend(next.into_iter().chain(new).copied());
        for tied in active.chunk_by_mut(|a, b| a.top == b.top) {
            tied.sort_unstable_by(by_position);
        }

        let pairs = (starting.len() as u64).min(4 * height as u64) * active.len() as u64;
        meter.charge(pairs.saturating_mul(REORDER_NS))?;
        let mut shifts = 0;
        for index in 1..active.len() {
            let mut at = index;
            let bottom = active[index].bottom;
            while at > 0 && active[at - 1].bottom > bottom {
                at -= 1;
            }
            if at < index {
                active[at..=index].rotate_right(1);
                shifts += (index - at) as u64;
                if shifts >= SHIFTS_PER_POLL {
                    meter.charge(shifts.saturating_mul(REORDER_NS))?;
                    shifts = 0;
                }
            }
        }
        meter.charge(shifts.saturating_mul(REORDER_NS))?;

        band += 1;
        carried.extend(active.drain(..).filter(|entry| end(&entry.edge) > band));
    }
}
