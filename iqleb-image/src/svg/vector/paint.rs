use std::fmt::Write;
use std::sync::Arc;

use usvg::{Paint, SpreadMethod};

use super::affine::Affine;
use super::draw::{in_range, transform_in_range, Draw};
use super::stream::{fixed, num};
use super::{Abort, RasterKind, VectorObject, REF_MARK};

const MIN_STOP_WIDTH: f64 = 1e-6;

pub(super) enum Ink {
    Rgb(String),
    Pattern(usize),
}

fn color(color: usvg::Color) -> String {
    [color.red, color.green, color.blue]
        .map(|channel| num(f64::from(channel) / 255.0))
        .join(" ")
}

fn function(stops: &[usvg::Stop]) -> Option<String> {
    if stops.len() < 2 || stops.iter().any(|stop| stop.opacity().get() < 1.0) {
        return None;
    }
    let mut points: Vec<(f64, usvg::Color)> = stops
        .iter()
        .map(|stop| (f64::from(stop.offset().get()), stop.color()))
        .collect();
    let (first, last) = (points[0], points[points.len() - 1]);
    if first.0 > 0.0 {
        points.insert(0, (0.0, first.1));
    }
    if last.0 < 1.0 {
        points.push((1.0, last.1));
    }
    let mut segments = Vec::new();
    let mut bounds = Vec::new();
    for pair in points.windows(2) {
        let ((start, from), (end, to)) = (pair[0], pair[1]);
        if end - start < MIN_STOP_WIDTH {
            continue;
        }
        segments.push(format!(
            "<< /FunctionType 2 /Domain [0 1] /C0 [{}] /C1 [{}] /N 1 >>",
            color(from),
            color(to)
        ));
        bounds.push(fixed(end, 9));
    }
    bounds.pop();
    match segments.len() {
        0 => None,
        1 => segments.pop(),
        count => Some(format!(
            "<< /FunctionType 3 /Domain [0 1] /Functions [{}] /Bounds [{}] /Encode [{}] >>",
            segments.join(" "),
            bounds.join(" "),
            encode(count)
        )),
    }
}

fn encode(segments: usize) -> String {
    let mut text = String::new();
    for index in 0..segments {
        if index > 0 {
            text.push(' ');
        }
        text.push_str("0 1");
    }
    text
}

impl Draw<'_> {
    pub(super) fn ink(&mut self, paint: &Paint, rel: Affine) -> Result<Ink, Abort> {
        match paint {
            Paint::Color(value) => Ok(Ink::Rgb(color(*value))),
            Paint::Pattern(_) => Err(Abort::Raster(RasterKind::Pattern)),
            Paint::LinearGradient(gradient) => {
                let (x1, y1, x2, y2) = (gradient.x1(), gradient.y1(), gradient.x2(), gradient.y2());
                let coords = [x1, y1, x2, y2]
                    .map(|value| num(f64::from(value)))
                    .join(" ");
                let shading = format!("/ShadingType 2 /Coords [{coords}]");
                self.gradient(
                    Arc::as_ptr(gradient) as usize,
                    gradient,
                    &[x1, y1, x2, y2],
                    shading,
                    rel,
                )
            }
            Paint::RadialGradient(gradient) => {
                let values = [
                    gradient.fx(),
                    gradient.fy(),
                    gradient.fr().get(),
                    gradient.cx(),
                    gradient.cy(),
                    gradient.r().get(),
                ];
                let coords = values.map(|value| num(f64::from(value))).join(" ");
                let shading = format!("/ShadingType 3 /Coords [{coords}]");
                self.gradient(
                    Arc::as_ptr(gradient) as usize,
                    gradient,
                    &values,
                    shading,
                    rel,
                )
            }
        }
    }

    fn gradient(
        &mut self,
        key: usize,
        base: &usvg::BaseGradient,
        numbers: &[f32],
        shading: String,
        rel: Affine,
    ) -> Result<Ink, Abort> {
        let transform = base.transform();
        let unsupported = base.spread_method() != SpreadMethod::Pad
            || !in_range(numbers)
            || !transform_in_range(transform);
        let Some(function) = function(base.stops()).filter(|_| !unsupported) else {
            return Err(Abort::Raster(RasterKind::Gradient));
        };
        let shading = match self.shadings.get(&key) {
            Some(&object) => object,
            None => {
                let object = self.add(VectorObject {
                    dictionary: format!(
                        "<< {shading} /ColorSpace /DeviceRGB /Function {function} /Extend [true true] >>"
                    ),
                    data: None,
                })?;
                self.shadings.insert(key, object);
                object
            }
        };
        let matrix = Affine::from(transform).then(rel).operands();
        let pattern = match self.patterns.get(&(shading, matrix.clone())) {
            Some(&object) => object,
            None => {
                let mut dictionary = String::new();
                let _ = write!(
                    dictionary,
                    "<< /PatternType 2 /Shading {REF_MARK}{shading}{REF_MARK} /Matrix [{matrix}] >>"
                );
                let object = self.add(VectorObject {
                    dictionary,
                    data: None,
                })?;
                self.patterns.insert((shading, matrix), object);
                object
            }
        };
        Ok(Ink::Pattern(pattern))
    }
}
