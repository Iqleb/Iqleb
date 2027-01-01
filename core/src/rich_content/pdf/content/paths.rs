use super::*;

pub(in crate::rich_content::pdf) const MAX_PAGE_RULES: usize = 4_096;
pub(in crate::rich_content::pdf) const RULE_BYTES: u64 = 32;
pub(super) const THIN_RECT_POINTS: f64 = 2.0;
const AXIS_TOLERANCE_POINTS: f64 = 0.01;

#[cfg(test)]
thread_local! {
    pub(in crate::rich_content::pdf) static RULE_STEPS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    pub(in crate::rich_content::pdf) static COLLECTED_RULES: std::cell::RefCell<Vec<Vec<Rule>>> = const { std::cell::RefCell::new(Vec::new()) };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::rich_content::pdf) enum RuleAxis {
    Horizontal,
    Vertical,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::rich_content::pdf) struct Rule {
    pub(in crate::rich_content::pdf) axis: RuleAxis,
    pub(in crate::rich_content::pdf) x_emu: i64,
    pub(in crate::rich_content::pdf) y_emu: i64,
    pub(in crate::rich_content::pdf) length_emu: i64,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Paint {
    Stroke,
    Fill,
    FillStroke,
}

pub(super) type Point = (f64, f64);
pub(super) type Bounds = [f64; 4];

#[derive(Default)]
pub(in crate::rich_content::pdf) struct Paths {
    pub(in crate::rich_content::pdf) rules: Vec<Rule>,
    pub(in crate::rich_content::pdf) dropped: u64,
    segments: Vec<(Point, Point)>,
    rectangles: Vec<Bounds>,
    current: Option<Point>,
    start: Option<Point>,
    clip_pending: bool,
    pub(super) clip: Option<Bounds>,
}

fn step() {
    #[cfg(test)]
    RULE_STEPS.set(RULE_STEPS.get() + 1);
}

pub(super) fn numbers<const N: usize>(operands: &[Token]) -> Option<[f64; N]> {
    let tail = operands.get(operands.len().checked_sub(N)?..)?;
    let mut values = [0.0; N];
    for (value, token) in values.iter_mut().zip(tail) {
        match token {
            Token::Number(number) if number.is_finite() => *value = *number,
            _ => return None,
        }
    }
    Some(values)
}

fn place(ctm: [f64; 6], x: f64, y: f64) -> Point {
    (x * ctm[0] + ctm[4], y * ctm[3] + ctm[5])
}

pub(super) fn straight(from: Point, to: Point) -> bool {
    (from.0 - to.0).abs() <= AXIS_TOLERANCE_POINTS || (from.1 - to.1).abs() <= AXIS_TOLERANCE_POINTS
}

pub(super) fn intersect(a: Bounds, b: Bounds) -> Bounds {
    [
        a[0].max(b[0]),
        a[1].max(b[1]),
        a[2].min(b[2]),
        a[3].min(b[3]),
    ]
}

pub(super) fn visible_area(clip: Option<Bounds>, canvas: CanvasSize) -> Bounds {
    let page = [
        0.0,
        0.0,
        canvas.width_emu as f64 / EMU_PER_POINT,
        canvas.height_emu as f64 / EMU_PER_POINT,
    ];
    clip.map_or(page, |clip| intersect(clip, page))
}

impl Paths {
    fn room(&mut self) -> bool {
        step();
        if self.segments.len() + self.rectangles.len() >= MAX_PAGE_RULES {
            self.dropped += 1;
            return false;
        }
        true
    }

    fn segment(&mut self, from: Point, to: Point) {
        if straight(from, to) && self.room() {
            self.segments.push((from, to));
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn handle(
        &mut self,
        operator: &str,
        operands: &[Token],
        ctm: [f64; 6],
        skewed: bool,
        visible: bool,
        budget: &mut PdfBudget<'_>,
        canvas: CanvasSize,
    ) -> Result<(), SafetyError> {
        let paint = match operator {
            "S" | "s" => Some(Paint::Stroke),
            "B" | "B*" | "b" | "b*" => Some(Paint::FillStroke),
            "f" | "F" | "f*" => Some(Paint::Fill),
            "n" => None,
            _ => {
                if !skewed {
                    self.operator(operator, operands, ctm);
                }
                return Ok(());
            }
        };
        if matches!(operator, "s" | "b" | "b*") {
            self.operator("h", &[], ctm);
        }
        self.finish(paint, budget, canvas, visible)
    }

    fn operator(&mut self, operator: &str, operands: &[Token], ctm: [f64; 6]) {
        match operator {
            "m" => {
                if let Some([x, y]) = numbers(operands) {
                    let point = place(ctm, x, y);
                    self.current = Some(point);
                    self.start = Some(point);
                }
            }
            "l" => {
                if let (Some([x, y]), Some(from)) = (numbers(operands), self.current) {
                    let to = place(ctm, x, y);
                    self.segment(from, to);
                    self.current = Some(to);
                }
            }
            "c" | "v" | "y" => {
                if let Some([x, y]) = numbers(operands) {
                    self.current = Some(place(ctm, x, y));
                }
            }
            "h" => {
                if let (Some(from), Some(to)) = (self.current, self.start) {
                    self.segment(from, to);
                    self.current = Some(to);
                }
            }
            "re" => {
                if let Some([x, y, width, height]) = numbers(operands) {
                    let (left, bottom) = place(ctm, x, y);
                    let (right, top) = place(ctm, x + width, y + height);
                    if self.room() {
                        self.rectangles.push([
                            left.min(right),
                            bottom.min(top),
                            left.max(right),
                            bottom.max(top),
                        ]);
                    }
                    self.current = Some((left, bottom));
                    self.start = Some((left, bottom));
                }
            }
            "W" | "W*" => self.clip_pending = true,
            _ => {}
        }
    }

    fn finish(
        &mut self,
        paint: Option<Paint>,
        budget: &mut PdfBudget<'_>,
        canvas: CanvasSize,
        visible: bool,
    ) -> Result<(), SafetyError> {
        let area = visible_area(self.clip, canvas);
        let segments = std::mem::take(&mut self.segments);
        let rectangles = std::mem::take(&mut self.rectangles);
        let outcome = match paint {
            Some(kind) if visible => {
                let mut result = Ok(());
                if kind != Paint::Fill {
                    for (from, to) in &segments {
                        result = result.and_then(|()| self.emit(*from, *to, area, budget, canvas));
                    }
                    for bounds in &rectangles {
                        for (from, to) in [
                            ((bounds[0], bounds[1]), (bounds[2], bounds[1])),
                            ((bounds[0], bounds[3]), (bounds[2], bounds[3])),
                            ((bounds[0], bounds[1]), (bounds[0], bounds[3])),
                            ((bounds[2], bounds[1]), (bounds[2], bounds[3])),
                        ] {
                            result =
                                result.and_then(|()| self.emit(from, to, area, budget, canvas));
                        }
                    }
                } else {
                    for bounds in &rectangles {
                        let (width, height) = (bounds[2] - bounds[0], bounds[3] - bounds[1]);
                        let (from, to) = if height <= THIN_RECT_POINTS && width > height {
                            let middle = (bounds[1] + bounds[3]) / 2.0;
                            ((bounds[0], middle), (bounds[2], middle))
                        } else if width <= THIN_RECT_POINTS && height > width {
                            let middle = (bounds[0] + bounds[2]) / 2.0;
                            ((middle, bounds[1]), (middle, bounds[3]))
                        } else {
                            continue;
                        };
                        result = result.and_then(|()| self.emit(from, to, area, budget, canvas));
                    }
                }
                result
            }
            _ => Ok(()),
        };
        if self.clip_pending {
            self.clip_pending = false;
            if segments.is_empty() && rectangles.len() == 1 {
                self.clip = Some(intersect(area, rectangles[0]));
            }
        }
        self.current = None;
        self.start = None;
        outcome
    }

    fn emit(
        &mut self,
        from: Point,
        to: Point,
        area: Bounds,
        budget: &mut PdfBudget<'_>,
        canvas: CanvasSize,
    ) -> Result<(), SafetyError> {
        step();
        let horizontal = (from.1 - to.1).abs() <= AXIS_TOLERANCE_POINTS;
        let (low, high, fixed) = if horizontal {
            (from.0.min(to.0), from.0.max(to.0), (from.1 + to.1) / 2.0)
        } else {
            (from.1.min(to.1), from.1.max(to.1), (from.0 + to.0) / 2.0)
        };
        let (along, across) = if horizontal { (0, 1) } else { (1, 0) };
        let low = low.max(area[along]);
        let high = high.min(area[along + 2]);
        if !(fixed >= area[across] && fixed <= area[across + 2] && high > low) {
            return Ok(());
        }
        if self.rules.len() >= MAX_PAGE_RULES {
            self.dropped += 1;
            return Ok(());
        }
        budget.retain(RULE_BYTES)?;
        let length_emu = points_to_emu(high - low)?;
        let (x, y) = if horizontal {
            (low, fixed)
        } else {
            (fixed, high)
        };
        let y_emu = canvas
            .height_emu
            .checked_sub(points_to_emu(y)?)
            .ok_or_else(|| malformed("path position exceeds the page canvas"))?;
        self.rules.push(Rule {
            axis: if horizontal {
                RuleAxis::Horizontal
            } else {
                RuleAxis::Vertical
            },
            x_emu: points_to_emu(x)?,
            y_emu,
            length_emu,
        });
        Ok(())
    }
}
