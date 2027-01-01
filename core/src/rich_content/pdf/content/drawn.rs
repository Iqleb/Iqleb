use super::paths::{intersect, numbers, straight, visible_area, Bounds, Point, THIN_RECT_POINTS};
use super::*;

#[derive(Clone, Copy)]
pub(super) struct View {
    frame: [f64; 6],
    clip: Option<Bounds>,
}

impl Default for View {
    fn default() -> Self {
        Self {
            frame: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
            clip: None,
        }
    }
}

impl View {
    pub(super) fn compose(&mut self, by: [f64; 6]) {
        let frame = self.frame;
        let turned = |x, y| (x * frame[0] + y * frame[2], x * frame[1] + y * frame[3]);
        let (a, b) = turned(by[0], by[1]);
        let (c, d) = turned(by[2], by[3]);
        let (e, f) = self.place(by[4], by[5]);
        self.frame = [a, b, c, d, e, f];
    }

    fn place(&self, x: f64, y: f64) -> Point {
        let [a, b, c, d, e, f] = self.frame;
        (x * a + y * c + e, x * b + y * d + f)
    }
}

#[derive(Default)]
struct Outline {
    start: Point,
    last: Point,
    bounds: Option<Bounds>,
    whole: Option<Bounds>,
    bent: bool,
    visible: bool,
    visible_and_bent: bool,
    wide: bool,
}

impl Outline {
    fn begin(&mut self, at: Point, area: Bounds) {
        self.close(area);
        self.start = at;
        self.last = at;
    }

    fn line(&mut self, to: Point) {
        self.bent |= !straight(self.last, to);
        self.reach(&[self.last, to]);
    }

    fn curve(&mut self, points: &[Point]) {
        self.bent = true;
        self.reach(&[self.last]);
        self.reach(points);
    }

    fn reach(&mut self, points: &[Point]) {
        for point in points {
            let here = [point.0, point.1, point.0, point.1];
            self.bounds = Some(self.bounds.map_or(here, |bounds| join(bounds, here)));
            self.last = *point;
        }
    }

    fn close(&mut self, area: Bounds) {
        let bent = std::mem::take(&mut self.bent);
        let Some(bounds) = self.bounds.take() else {
            return;
        };
        self.whole = Some(self.whole.map_or(bounds, |whole| join(whole, bounds)));
        let seen = intersect(bounds, area);
        if seen[0] > seen[2] || seen[1] > seen[3] {
            return;
        }
        self.visible = true;
        self.visible_and_bent |= bent;
        self.wide |= !is_thin(seen);
    }
}

fn join(a: Bounds, b: Bounds) -> Bounds {
    [
        a[0].min(b[0]),
        a[1].min(b[1]),
        a[2].max(b[2]),
        a[3].max(b[3]),
    ]
}

fn is_thin(area: Bounds) -> bool {
    (area[2] - area[0]).min(area[3] - area[1]) <= THIN_RECT_POINTS
}

#[derive(Default)]
pub(in crate::rich_content::pdf) struct Drawn {
    pub(in crate::rich_content::pdf) drawings: u64,
    pub(in crate::rich_content::pdf) lines: u64,
    pub(super) view: View,
    outline: Outline,
    clip_pending: bool,
}

impl Drawn {
    pub(super) fn handle(
        &mut self,
        operator: &str,
        operands: &[Token],
        canvas: CanvasSize,
        white_fill: bool,
        visible: bool,
    ) {
        let view = self.view;
        let outline = &mut self.outline;
        let (fills, strokes) = match operator {
            "cm" => {
                if let Some(values) = numbers(operands) {
                    self.view.compose(values);
                }
                return;
            }
            "m" => {
                if let Some([x, y]) = numbers(operands) {
                    outline.begin(view.place(x, y), visible_area(view.clip, canvas));
                }
                return;
            }
            "l" => {
                if let Some([x, y]) = numbers(operands) {
                    outline.line(view.place(x, y));
                }
                return;
            }
            "c" => {
                if let Some([a, b, c, d, x, y]) = numbers(operands) {
                    outline.curve(&[view.place(a, b), view.place(c, d), view.place(x, y)]);
                }
                return;
            }
            "v" | "y" => {
                if let Some([a, b, x, y]) = numbers(operands) {
                    outline.curve(&[view.place(a, b), view.place(x, y)]);
                }
                return;
            }
            "re" => {
                if let Some([x, y, width, height]) = numbers(operands) {
                    outline.begin(view.place(x, y), visible_area(view.clip, canvas));
                    outline.line(view.place(x + width, y));
                    outline.line(view.place(x + width, y + height));
                    outline.line(view.place(x, y + height));
                    outline.line(view.place(x, y));
                }
                return;
            }
            "h" => return outline.line(outline.start),
            "W" | "W*" => {
                self.clip_pending = true;
                return;
            }
            "sh" => {
                self.drawings += u64::from(visible && !is_thin(visible_area(view.clip, canvas)));
                return;
            }
            "n" => (false, false),
            "f" | "F" | "f*" => (true, false),
            "S" => (false, true),
            "B" | "B*" => (true, true),
            "s" | "b" | "b*" => {
                outline.line(outline.start);
                (operator != "s", true)
            }
            _ => return,
        };
        outline.close(visible_area(view.clip, canvas));
        let outline = std::mem::take(outline);
        let fills = fills && !white_fill;
        if visible && ((fills && outline.wide) || (strokes && outline.visible_and_bent)) {
            self.drawings += 1;
        } else if visible && (fills || strokes) && outline.visible {
            self.lines += 1;
        }
        if std::mem::take(&mut self.clip_pending) {
            if let Some(whole) = outline.whole {
                self.view.clip = Some(view.clip.map_or(whole, |clip| intersect(clip, whole)));
            }
        }
    }
}
