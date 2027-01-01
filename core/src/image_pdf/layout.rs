use std::ops::RangeInclusive;

use iqleb_image::Resolution;

use super::{PdfPageOptions, PdfPageSize};

pub(crate) const POINTS_PER_INCH: f64 = 72.0;
pub(crate) const MM_PER_INCH: f64 = 25.4;
pub(crate) const FALLBACK_DPI: f64 = 96.0;
pub(crate) const TRUSTED_DPI: RangeInclusive<f64> = 10.0..=10_000.0;
pub(crate) const MAX_PAGE_SIDE: f64 = 14_400.0;
pub(crate) const MIN_PAGE_SIDE: f64 = 3.0;

const A4: Size = Size {
    width: 210.0 / MM_PER_INCH * POINTS_PER_INCH,
    height: 297.0 / MM_PER_INCH * POINTS_PER_INCH,
};
const LETTER: Size = Size {
    width: 612.0,
    height: 792.0,
};

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Size {
    pub(crate) width: f64,
    pub(crate) height: f64,
}

impl Size {
    fn scaled(self, factor: f64) -> Size {
        Size {
            width: self.width * factor,
            height: self.height * factor,
        }
    }

    fn inset(self, margin: f64) -> Size {
        Size {
            width: self.width - 2.0 * margin,
            height: self.height - 2.0 * margin,
        }
    }

    fn fitting_scale(self, room: Size) -> f64 {
        (room.width / self.width).min(room.height / self.height)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Rect {
    pub(crate) x: f64,
    pub(crate) y: f64,
    pub(crate) width: f64,
    pub(crate) height: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Placement {
    pub(crate) page: Size,
    pub(crate) image: Rect,
    pub(crate) scale: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Corner {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

pub(crate) fn trusted_dpi(declared: Option<Resolution>) -> Resolution {
    declared
        .filter(|dpi| TRUSTED_DPI.contains(&dpi.x) && TRUSTED_DPI.contains(&dpi.y))
        .unwrap_or(Resolution {
            x: FALLBACK_DPI,
            y: FALLBACK_DPI,
        })
}

pub(crate) fn place(displayed: (u32, u32), dpi: Resolution, options: PdfPageOptions) -> Placement {
    let natural = Size {
        width: f64::from(displayed.0) / dpi.x * POINTS_PER_INCH,
        height: f64::from(displayed.1) / dpi.y * POINTS_PER_INCH,
    };
    let margin = options.margin_points();
    let (page, scale) = match options.page_size() {
        PdfPageSize::Original => {
            let room = Size {
                width: MAX_PAGE_SIDE,
                height: MAX_PAGE_SIDE,
            }
            .inset(margin);
            let scale = natural.fitting_scale(room).min(1.0);
            let content = natural.scaled(scale);
            let page = Size {
                width: (content.width + 2.0 * margin).max(MIN_PAGE_SIDE),
                height: (content.height + 2.0 * margin).max(MIN_PAGE_SIDE),
            };
            (page, scale)
        }
        PdfPageSize::A4 | PdfPageSize::Letter => {
            let portrait = if options.page_size() == PdfPageSize::A4 {
                A4
            } else {
                LETTER
            };
            let page = if natural.width > natural.height {
                Size {
                    width: portrait.height,
                    height: portrait.width,
                }
            } else {
                portrait
            };
            (page, natural.fitting_scale(page.inset(margin)).min(1.0))
        }
    };
    let content = natural.scaled(scale);
    Placement {
        page,
        scale,
        image: Rect {
            x: (page.width - content.width) / 2.0,
            y: (page.height - content.height) / 2.0,
            width: content.width,
            height: content.height,
        },
    }
}

pub(crate) fn swaps_axes(orientation: u8) -> bool {
    matches!(orientation, 5..=8)
}

pub(crate) fn displayed_corners(orientation: u8) -> [Corner; 4] {
    use Corner::{BottomLeft as BL, BottomRight as BR, TopLeft as TL, TopRight as TR};
    match orientation {
        2 => [TR, TL, BR, BL],
        3 => [BR, BL, TR, TL],
        4 => [BL, BR, TL, TR],
        5 => [TL, BL, TR, BR],
        6 => [TR, BR, TL, BL],
        7 => [BR, TR, BL, TL],
        8 => [BL, TL, BR, TR],
        _ => [TL, TR, BL, BR],
    }
}

pub(crate) fn corner_point(rect: Rect, corner: Corner) -> (f64, f64) {
    let right = rect.x + rect.width;
    let top = rect.y + rect.height;
    match corner {
        Corner::TopLeft => (rect.x, top),
        Corner::TopRight => (right, top),
        Corner::BottomLeft => (rect.x, rect.y),
        Corner::BottomRight => (right, rect.y),
    }
}

pub(crate) fn image_matrix(rect: Rect, orientation: u8) -> [f64; 6] {
    let [top_left, _, bottom_left, bottom_right] =
        displayed_corners(orientation).map(|corner| corner_point(rect, corner));
    let (ox, oy) = bottom_left;
    [
        bottom_right.0 - ox,
        bottom_right.1 - oy,
        top_left.0 - ox,
        top_left.1 - oy,
        ox,
        oy,
    ]
}

#[cfg(test)]
mod tests;
