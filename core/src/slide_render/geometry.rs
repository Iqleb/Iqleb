use std::f32::consts::{FRAC_PI_2, PI};

use super::scene::Segment;
use crate::rich_content::{PathCommand, PathPoint, PresetGeometry, ShapePath};

const KAPPA: f32 = 0.552_284_8;
const REGULAR_PENTAGON_HEIGHT: f32 = 1.809_017;
const REGULAR_PENTAGON_HALF_WIDTH: f32 = 0.951_056_5;
const INNER_STAR_RATIO: f32 = 0.381_966;

pub(super) fn polygon(points: &[(f32, f32)]) -> Vec<Segment> {
    let mut segments = Vec::new();
    for (index, &(x, y)) in points.iter().enumerate() {
        segments.push(if index == 0 {
            Segment::Move(x, y)
        } else {
            Segment::Line(x, y)
        });
    }
    segments.push(Segment::Close);
    segments
}

pub(super) fn rectangle(x: f32, y: f32, w: f32, h: f32) -> Vec<Segment> {
    polygon(&[(x, y), (x + w, y), (x + w, y + h), (x, y + h)])
}

pub(super) fn line(w: f32, h: f32) -> Vec<Segment> {
    vec![Segment::Move(0.0, 0.0), Segment::Line(w, h)]
}

fn ellipse(w: f32, h: f32) -> Vec<Segment> {
    let (rx, ry) = (w / 2.0, h / 2.0);
    let (kx, ky) = (rx * KAPPA, ry * KAPPA);
    vec![
        Segment::Move(w, ry),
        Segment::Cubic(w, ry + ky, rx + kx, h, rx, h),
        Segment::Cubic(rx - kx, h, 0.0, ry + ky, 0.0, ry),
        Segment::Cubic(0.0, ry - ky, rx - kx, 0.0, rx, 0.0),
        Segment::Cubic(rx + kx, 0.0, w, ry - ky, w, ry),
        Segment::Close,
    ]
}

fn rounded(w: f32, h: f32, radius: f32) -> Vec<Segment> {
    let r = radius.min(w / 2.0).min(h / 2.0);
    let k = r * KAPPA;
    vec![
        Segment::Move(r, 0.0),
        Segment::Line(w - r, 0.0),
        Segment::Cubic(w - r + k, 0.0, w, r - k, w, r),
        Segment::Line(w, h - r),
        Segment::Cubic(w, h - r + k, w - r + k, h, w - r, h),
        Segment::Line(r, h),
        Segment::Cubic(r - k, h, 0.0, h - r + k, 0.0, h - r),
        Segment::Line(0.0, r),
        Segment::Cubic(0.0, r - k, r - k, 0.0, r, 0.0),
        Segment::Close,
    ]
}

fn pentagon_point(angle: f32, radius: f32, w: f32, h: f32) -> (f32, f32) {
    (
        w / 2.0 + w / 2.0 * radius * angle.cos() / REGULAR_PENTAGON_HALF_WIDTH,
        h * (1.0 + radius * angle.sin()) / REGULAR_PENTAGON_HEIGHT,
    )
}

fn pentagon(w: f32, h: f32) -> Vec<Segment> {
    let points: Vec<(f32, f32)> = (0..5)
        .map(|k| pentagon_point(-FRAC_PI_2 + k as f32 * 2.0 * PI / 5.0, 1.0, w, h))
        .collect();
    polygon(&points)
}

fn star(w: f32, h: f32) -> Vec<Segment> {
    let points: Vec<(f32, f32)> = (0..10)
        .map(|k| {
            let radius = if k % 2 == 0 { 1.0 } else { INNER_STAR_RATIO };
            pentagon_point(-FRAC_PI_2 + k as f32 * PI / 5.0, radius, w, h)
        })
        .collect();
    polygon(&points)
}

fn right_arrow(w: f32, h: f32) -> Vec<(f32, f32)> {
    let head = (w.min(h) * 0.5).min(w);
    let neck = w - head;
    vec![
        (0.0, h * 0.25),
        (neck, h * 0.25),
        (neck, 0.0),
        (w, h / 2.0),
        (neck, h),
        (neck, h * 0.75),
        (0.0, h * 0.75),
    ]
}

pub(super) fn preset(geometry: PresetGeometry, w: f32, h: f32) -> Vec<Segment> {
    let ss = w.min(h);
    match geometry {
        PresetGeometry::Rectangle => rectangle(0.0, 0.0, w, h),
        PresetGeometry::RoundedRectangle => rounded(w, h, ss * 0.166_67),
        PresetGeometry::Ellipse => ellipse(w, h),
        PresetGeometry::Triangle => polygon(&[(w / 2.0, 0.0), (w, h), (0.0, h)]),
        PresetGeometry::RightTriangle => polygon(&[(0.0, 0.0), (0.0, h), (w, h)]),
        PresetGeometry::Diamond => {
            polygon(&[(w / 2.0, 0.0), (w, h / 2.0), (w / 2.0, h), (0.0, h / 2.0)])
        }
        PresetGeometry::Parallelogram => {
            let inset = (ss * 0.25).min(w);
            polygon(&[(inset, 0.0), (w, 0.0), (w - inset, h), (0.0, h)])
        }
        PresetGeometry::Trapezoid => {
            let inset = (ss * 0.25).min(w / 2.0);
            polygon(&[(0.0, h), (inset, 0.0), (w - inset, 0.0), (w, h)])
        }
        PresetGeometry::Pentagon => pentagon(w, h),
        PresetGeometry::Hexagon => {
            let inset = (ss * 0.25).min(w / 2.0);
            polygon(&[
                (0.0, h / 2.0),
                (inset, 0.0),
                (w - inset, 0.0),
                (w, h / 2.0),
                (w - inset, h),
                (inset, h),
            ])
        }
        PresetGeometry::Octagon => {
            let cut = (ss * 0.292_89).min(w / 2.0).min(h / 2.0);
            polygon(&[
                (0.0, cut),
                (cut, 0.0),
                (w - cut, 0.0),
                (w, cut),
                (w, h - cut),
                (w - cut, h),
                (cut, h),
                (0.0, h - cut),
            ])
        }
        PresetGeometry::Star5 => star(w, h),
        PresetGeometry::RightArrow => polygon(&right_arrow(w, h)),
        PresetGeometry::LeftArrow => {
            let points: Vec<(f32, f32)> =
                right_arrow(w, h).iter().map(|&(x, y)| (w - x, y)).collect();
            polygon(&points)
        }
        PresetGeometry::DownArrow => {
            let points: Vec<(f32, f32)> = right_arrow(h, w).iter().map(|&(x, y)| (y, x)).collect();
            polygon(&points)
        }
        PresetGeometry::UpArrow => {
            let points: Vec<(f32, f32)> =
                right_arrow(h, w).iter().map(|&(x, y)| (y, h - x)).collect();
            polygon(&points)
        }
        PresetGeometry::Chevron => {
            let depth = (ss * 0.5).min(w);
            polygon(&[
                (0.0, 0.0),
                (w - depth, 0.0),
                (w, h / 2.0),
                (w - depth, h),
                (0.0, h),
                (depth, h / 2.0),
            ])
        }
    }
}

pub(super) fn hatch(w: f32, h: f32, step: f32) -> Vec<Segment> {
    let mut segments = Vec::new();
    let mut offset = step;
    while offset < w + h {
        let x0 = offset.min(w);
        let y0 = offset - x0;
        let y1 = offset.min(h);
        let x1 = offset - y1;
        segments.push(Segment::Move(x0, y0));
        segments.push(Segment::Line(x1, y1));
        offset += step;
    }
    segments
}

pub(super) fn custom(path: &ShapePath, w: f32, h: f32) -> Vec<Segment> {
    let (scale_x, scale_y) = (w / path.width as f32, h / path.height as f32);
    let at = |point: PathPoint| (point.x as f32 * scale_x, point.y as f32 * scale_y);
    path.commands
        .iter()
        .map(|command| match *command {
            PathCommand::Move(to) => {
                let (x, y) = at(to);
                Segment::Move(x, y)
            }
            PathCommand::Line(to) => {
                let (x, y) = at(to);
                Segment::Line(x, y)
            }
            PathCommand::Cubic(a, b, to) => {
                let ((x1, y1), (x2, y2), (x, y)) = (at(a), at(b), at(to));
                Segment::Cubic(x1, y1, x2, y2, x, y)
            }
            PathCommand::Close => Segment::Close,
        })
        .collect()
}
