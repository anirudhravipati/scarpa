//! View transform for the plan viewport: world millimetres (y up) <-> window pixels (y down).
//!
//! All camera math is `f64`; the residual `world - center` is projected in `f64` and only
//! then cast to `f32` pixels, so large model coordinates never go through an `f32` world.
//! Adapted from the validated `loop/experiments/gpui-spike/src/camera.rs`.

use crate::model::Pt;

/// Screen-space rectangle in window coordinates (what `Bounds<Pixels>` hands to an Element).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScreenRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl ScreenRect {
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x <= self.x + self.w && y >= self.y && y <= self.y + self.h
    }

    pub fn centre(&self) -> (f64, f64) {
        (
            self.x as f64 + self.w as f64 * 0.5,
            self.y as f64 + self.h as f64 * 0.5,
        )
    }

    pub fn from_bounds(bounds: gpui::Bounds<gpui::Pixels>) -> Self {
        Self {
            x: bounds.origin.x.as_f32(),
            y: bounds.origin.y.as_f32(),
            w: bounds.size.width.as_f32(),
            h: bounds.size.height.as_f32(),
        }
    }
}

pub const MIN_PX_PER_MM: f64 = 0.004;
pub const MAX_PX_PER_MM: f64 = 60.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    /// World point (mm) shown at the centre of the viewport.
    pub center: Pt,
    /// Screen pixels per world millimetre.
    pub px_per_mm: f64,
}

impl Camera {
    pub fn new(center: Pt, px_per_mm: f64) -> Self {
        Self {
            center,
            px_per_mm: px_per_mm.clamp(MIN_PX_PER_MM, MAX_PX_PER_MM),
        }
    }

    /// Fit a world bounding box with a pixel margin on all sides.
    pub fn fit(min: Pt, max: Pt, vp: ScreenRect, margin: f32) -> Self {
        let world_w = (max.x - min.x).max(1.0);
        let world_h = (max.y - min.y).max(1.0);
        let avail_w = (vp.w - 2.0 * margin).max(1.0) as f64;
        let avail_h = (vp.h - 2.0 * margin).max(1.0) as f64;
        let scale = (avail_w / world_w).min(avail_h / world_h);
        Camera::new(
            Pt::new((min.x + max.x) * 0.5, (min.y + max.y) * 0.5),
            scale,
        )
    }

    pub fn world_to_screen(&self, w: Pt, vp: &ScreenRect) -> (f32, f32) {
        let (cx, cy) = vp.centre();
        let dx = (w.x - self.center.x) * self.px_per_mm;
        let dy = (w.y - self.center.y) * self.px_per_mm;
        ((cx + dx) as f32, (cy - dy) as f32)
    }

    pub fn screen_to_world(&self, sx: f32, sy: f32, vp: &ScreenRect) -> Pt {
        let (cx, cy) = vp.centre();
        let dx = (sx as f64 - cx) / self.px_per_mm;
        let dy = (cy - sy as f64) / self.px_per_mm;
        Pt::new(self.center.x + dx, self.center.y + dy)
    }

    /// Zoom by `factor` keeping the world point under `(sx, sy)` pinned to that pixel.
    pub fn zoom_at(&mut self, factor: f64, sx: f32, sy: f32, vp: &ScreenRect) {
        if !(factor.is_finite() && factor > 0.0) {
            return;
        }
        let anchor = self.screen_to_world(sx, sy, vp);
        let new_scale = (self.px_per_mm * factor).clamp(MIN_PX_PER_MM, MAX_PX_PER_MM);
        self.px_per_mm = new_scale;
        let (cx, cy) = vp.centre();
        self.center.x = anchor.x - (sx as f64 - cx) / new_scale;
        self.center.y = anchor.y - (cy - sy as f64) / new_scale;
    }

    /// Drag the content by a screen-space delta (pixels): dragging right moves the plan right.
    pub fn pan_by_screen(&mut self, dx: f32, dy: f32) {
        self.center.x -= dx as f64 / self.px_per_mm;
        self.center.y += dy as f64 / self.px_per_mm;
    }

    /// Format the zoom as an AutoCAD-like scale relative to 1 px = 1 mm on a 96 dpi screen.
    pub fn scale_label(&self) -> String {
        let denom = 3.779528 / self.px_per_mm;
        if denom >= 1.0 {
            format!("1:{denom:.0}")
        } else {
            format!("{:.1}:1", self.px_per_mm / 3.779528)
        }
    }

    /// A grid / snap cell spacing that stays readable at the current zoom.
    pub fn adaptive_step(&self, base: f64) -> f64 {
        let mut step = base.max(0.001);
        while step * self.px_per_mm < 11.0 {
            step *= 5.0;
        }
        while step * self.px_per_mm > 90.0 {
            step /= 5.0;
        }
        step
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vp() -> ScreenRect {
        ScreenRect { x: 10.0, y: 40.0, w: 800.0, h: 600.0 }
    }

    #[test]
    fn world_screen_round_trip() {
        let cam = Camera::new(Pt::new(4_500_000.0, -2_000_000.0), 0.05);
        let v = vp();
        let w = Pt::new(4_501_200.5, -1_999_100.25);
        let (sx, sy) = cam.world_to_screen(w, &v);
        let back = cam.screen_to_world(sx, sy, &v);
        assert!((back.x - w.x).abs() < 1e-3, "x residual {}", (back.x - w.x).abs());
        assert!((back.y - w.y).abs() < 1e-3, "y residual {}", (back.y - w.y).abs());
    }

    #[test]
    fn y_axis_is_up_in_world_and_down_on_screen() {
        let cam = Camera::new(Pt::new(0.0, 0.0), 0.1);
        let v = vp();
        let (_, sy_low) = cam.world_to_screen(Pt::new(0.0, 0.0), &v);
        let (_, sy_high) = cam.world_to_screen(Pt::new(0.0, 1000.0), &v);
        assert!(sy_high < sy_low, "greater world y must be higher on screen (smaller pixel y)");
    }

    #[test]
    fn zoom_at_pins_the_anchor_world_point() {
        let mut cam = Camera::new(Pt::new(4000.0, 2500.0), 0.08);
        let v = vp();
        let anchor_px = (240.0, 520.0);
        let before = cam.screen_to_world(anchor_px.0, anchor_px.1, &v);
        cam.zoom_at(1.25, anchor_px.0, anchor_px.1, &v);
        let after = cam.screen_to_world(anchor_px.0, anchor_px.1, &v);
        assert!((before.x - after.x).abs() < 1e-6, "anchor x drifted");
        assert!((before.y - after.y).abs() < 1e-6, "anchor y drifted");
        assert!((cam.px_per_mm - 0.1).abs() < 1e-12);
    }

    #[test]
    fn zoom_is_clamped() {
        let mut cam = Camera::new(Pt::new(0.0, 0.0), 0.08);
        let v = vp();
        cam.zoom_at(1e9, 100.0, 100.0, &v);
        assert_eq!(cam.px_per_mm, MAX_PX_PER_MM);
        cam.zoom_at(1e-12, 100.0, 100.0, &v);
        assert_eq!(cam.px_per_mm, MIN_PX_PER_MM);
    }

    #[test]
    fn fit_centres_bounds_with_margin() {
        let v = ScreenRect { x: 0.0, y: 0.0, w: 1000.0, h: 600.0 };
        let cam = Camera::fit(Pt::new(0.0, 0.0), Pt::new(8000.0, 5000.0), v, 50.0);
        assert!((cam.center.x - 4000.0).abs() < 1e-9);
        assert!((cam.center.y - 2500.0).abs() < 1e-9);
        assert!((cam.px_per_mm - 500.0 / 5000.0).abs() < 1e-12);
    }

    #[test]
    fn pan_follows_the_hand() {
        let mut cam = Camera::new(Pt::new(4000.0, 2500.0), 0.1);
        let v = vp();
        let (sx0, sy0) = cam.world_to_screen(Pt::new(4000.0, 2500.0), &v);
        cam.pan_by_screen(30.0, -12.0);
        let (sx1, sy1) = cam.world_to_screen(Pt::new(4000.0, 2500.0), &v);
        assert!((sx1 - sx0 - 30.0).abs() < 1e-3);
        assert!((sy1 - sy0 + 12.0).abs() < 1e-3);
    }
}
