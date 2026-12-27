//! The damaged part of a window: a list of rectangles, never widened into their bounding box.
//!
//! With one bounding box, a meter in one corner and a playhead in the other would repaint
//! everything between them. A rectangle is dropped only when
//! another one already covers it.

use crate::geom::Rect;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Damage {
    rects: Vec<Rect>,
}

impl Damage {
    pub fn add(&mut self, r: Rect) {
        if r.is_empty() || self.rects.iter().any(|d| d.contains_rect(&r)) {
            return;
        }
        self.rects.retain(|d| !r.contains_rect(d));
        self.rects.push(r);
    }

    pub fn is_empty(&self) -> bool {
        self.rects.is_empty()
    }

    pub fn rects(&self) -> &[Rect] {
        &self.rects
    }

    pub fn take(&mut self) -> Vec<Rect> {
        std::mem::take(&mut self.rects)
    }
}
