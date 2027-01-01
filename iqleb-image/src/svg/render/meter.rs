use tiny_skia::{IntSize, Pixmap};

use crate::svg::{MAX_SVG_REACH_PIXELS, MAX_SVG_WORK_SECONDS};

pub const NODE_NS: u64 = 1_000;
pub const LAYER_NS_PER_PIXEL: u64 = 10;
pub const STENCIL_NS_PER_PIXEL: u64 = 4;
const BYTES_PER_PIXEL: u64 = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stop {
    Work,
    Cancelled,
    Reach,
}

pub fn reach(rect: tiny_skia::Rect, transform: tiny_skia::Transform) -> Result<(), Stop> {
    let limit = MAX_SVG_REACH_PIXELS as f32;
    let within = |rect: tiny_skia::Rect| {
        rect.left() >= -limit
            && rect.top() >= -limit
            && rect.right() <= limit
            && rect.bottom() <= limit
    };
    if rect.transform(transform).is_some_and(within) {
        Ok(())
    } else {
        Err(Stop::Reach)
    }
}

pub struct Meter<'a> {
    pub work_ns: u64,
    pub peak_bytes: u64,
    live_bytes: u64,
    cancelled: &'a dyn Fn() -> bool,
}

impl<'a> Meter<'a> {
    pub fn new(cancelled: &'a dyn Fn() -> bool) -> Self {
        Meter {
            work_ns: 0,
            peak_bytes: 0,
            live_bytes: 0,
            cancelled,
        }
    }

    pub fn charge(&mut self, ns: u64) -> Result<(), Stop> {
        self.work_ns = self.work_ns.saturating_add(ns);
        if (self.cancelled)() {
            Err(Stop::Cancelled)
        } else if self.work_ns / 1_000_000_000 > MAX_SVG_WORK_SECONDS {
            Err(Stop::Work)
        } else {
            Ok(())
        }
    }

    pub fn hold(&mut self, bytes: u64) {
        self.live_bytes = self.live_bytes.saturating_add(bytes);
        self.peak_bytes = self.peak_bytes.max(self.live_bytes);
    }

    pub fn release(&mut self, bytes: u64) {
        self.live_bytes = self.live_bytes.saturating_sub(bytes);
    }
}

pub struct Surface {
    pub width: u32,
    pub height: u32,
    pub pixels: Option<Pixmap>,
}

impl Surface {
    pub fn new(meter: &mut Meter, width: u32, height: u32, paint: bool) -> Option<Surface> {
        IntSize::from_wh(width, height).filter(|_| width <= i32::MAX as u32 / 4)?;
        let pixels = if paint {
            Some(Pixmap::new(width, height)?)
        } else {
            None
        };
        let surface = Surface {
            width,
            height,
            pixels,
        };
        meter.hold(surface.bytes());
        Some(surface)
    }

    pub fn area(&self) -> u64 {
        u64::from(self.width).saturating_mul(u64::from(self.height))
    }

    pub fn bytes(&self) -> u64 {
        self.area().saturating_mul(BYTES_PER_PIXEL)
    }

    pub fn child(&self, meter: &mut Meter, width: u32, height: u32) -> Option<Surface> {
        Surface::new(meter, width, height, self.pixels.is_some())
    }

    pub fn release(self, meter: &mut Meter) -> Option<Pixmap> {
        meter.release(self.bytes());
        self.pixels
    }
}
