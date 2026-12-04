//! Layout metrics and motion for the Start Page.
//!
//! The Start Page is always landscape (the Android activity is
//! `sensorLandscape`), but "landscape" spans a 5-inch phone at ~740x360 points
//! and a tablet at 1280x800. A single `width < 860` breakpoint made everything
//! either phone-sized or desktop-sized, so on a tall tablet the cards were tiny
//! and on a short phone the chrome ate the content.
//!
//! [`Metrics`] derives one scale from the **short side** of the viewport — the
//! dimension landscape actually runs out of — and sizes the chrome, the type and
//! the card grid from it, then picks the column count that fits. Every size in
//! the page comes from here, so the layout adapts to density and screen size
//! together instead of guessing from width alone.
//!
//! The motion lives here too: the navigation pill slides between sections, a
//! section change cross-fades and slides, and cards arrive a few milliseconds
//! apart. All of it is gated on `crate::motion`.

use std::cell::RefCell;
use std::time::Instant;

use egui::{Context, Pos2, Rect};

/// Everything the Start Page sizes itself from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Metrics {
    /// Multiplier for chrome and type, from the viewport's short side.
    pub scale: f32,
    /// A narrow landscape screen: tighter chrome, fewer columns.
    pub compact: bool,
    pub nav_w: f32,
    pub top_h: f32,
    pub pad: f32,
    pub gap: f32,
    pub card_w: f32,
    pub columns: usize,
    pub title: f32,
    pub body: f32,
    pub small: f32,
    pub nav_row: f32,
}

impl Metrics {
    /// Derive the layout for this frame's viewport.
    pub fn of(view: Rect) -> Metrics {
        let w = view.width().max(320.0);
        let h = view.height().max(240.0);
        // Landscape runs out of height first. 460 points is the design height;
        // below it everything shrinks together, above it grows, gently.
        let scale = (h / 460.0).clamp(0.78, 1.28);
        let compact = w < 900.0;
        let nav_w = (if compact { 178.0 } else { 216.0 }) * scale;
        let pad = (if compact { 14.0 } else { 22.0 }) * scale;
        let gap = 12.0 * scale;
        let avail = (w - nav_w - pad * 2.0).max(160.0);
        // Aim for cards around 210 points wide, but never fewer than two
        // columns: a single column of templates wastes a landscape screen.
        let want = (avail / (210.0 * scale)).floor() as usize;
        let columns = want.clamp(2, 5);
        let card_w = ((avail - gap * (columns as f32 - 1.0)) / columns as f32).max(120.0);
        Metrics {
            scale,
            compact,
            nav_w,
            top_h: 48.0 * scale,
            pad,
            gap,
            card_w,
            columns,
            title: 23.0 * scale,
            body: 13.5 * scale,
            small: 11.0 * scale,
            nav_row: 34.0 * scale,
        }
    }
}

#[derive(Default)]
struct Fx {
    metrics: Option<Metrics>,
    /// The navigation pill's current top, smoothed toward the active row.
    pill_y: Option<f32>,
    pill_h: f32,
    /// The rect computed last frame, painted before the rows so it sits behind
    /// their labels. Layout is stable frame to frame, so one frame of lag is
    /// invisible and keeps the paint order correct without a second layer.
    pill_draw: Option<Rect>,
    /// When the section last changed, and which one it is.
    section: String,
    section_at: Option<Instant>,
    /// When this page first drew, for the card cascade.
    born: Option<Instant>,
    /// Cards drawn so far this frame, so each gets the next slot in the cascade.
    card_n: usize,
}

thread_local! {
    static FX: RefCell<Fx> = RefCell::new(Fx::default());
}

/// Publish this frame's metrics and return them.
pub fn begin(ctx: &Context) -> Metrics {
    let m = Metrics::of(ctx.content_rect());
    FX.with(|f| {
        let mut f = f.borrow_mut();
        f.metrics = Some(m);
        f.card_n = 0;
        if f.born.is_none() {
            f.born = Some(Instant::now());
        }
    });
    m
}

/// This frame's metrics, or a sane default if the page has not begun.
pub fn metrics() -> Metrics {
    FX.with(|f| f.borrow().metrics).unwrap_or_else(|| Metrics::of(Rect::from_min_size(Pos2::ZERO, egui::vec2(1000.0, 460.0))))
}

/// Reset when the Start Page closes, so reopening replays the arrival.
pub fn end() {
    FX.with(|f| {
        let mut f = f.borrow_mut();
        *f = Fx::default();
    });
}

/// The sliding highlight behind the active navigation row.
///
/// `target` is the active row's rect this frame. The pill travels to it instead
/// of teleporting, which is what makes switching sections read as one continuous
/// surface rather than two separate highlights.
pub fn nav_pill(ctx: &Context, target: Option<Rect>) -> Option<Rect> {
    let anim = crate::motion::enabled();
    let dt = ctx.input(|i| i.stable_dt).clamp(0.0, 0.05);
    FX.with(|f| {
        let mut f = f.borrow_mut();
        let Some(t) = target else {
            // No active row visible (scrolled away): keep the pill where it was
            // so it does not jump when the row comes back.
            return None;
        };
        f.pill_h = t.height();
        let y = match (f.pill_y, anim) {
            (Some(y), true) => {
                // Exponential approach, frame-rate independent.
                let k = 1.0 - (-dt / 0.055).exp();
                let next = y + (t.min.y - y) * k;
                if (next - t.min.y).abs() < 0.4 { t.min.y } else { next }
            }
            _ => t.min.y,
        };
        f.pill_y = Some(y);
        let r = Rect::from_min_size(Pos2::new(t.min.x, y), egui::vec2(t.width(), f.pill_h));
        f.pill_draw = Some(r);
        Some(r)
    })
}

/// The pill rect to paint this frame, behind the navigation labels.
pub fn pill_to_paint() -> Option<Rect> {
    FX.with(|f| f.borrow().pill_draw)
}

/// Opacity and horizontal offset for the section body, after a section change.
pub fn section(ctx: &Context, key: &str) -> (f32, f32) {
    if !crate::motion::enabled() {
        FX.with(|f| {
            let mut f = f.borrow_mut();
            f.section = key.to_string();
            f.section_at = None;
        });
        return (1.0, 0.0);
    }
    let _ = ctx;
    FX.with(|f| {
        let mut f = f.borrow_mut();
        if f.section != key {
            f.section = key.to_string();
            f.section_at = Some(Instant::now());
            f.born = Some(Instant::now());
        }
        let Some(at) = f.section_at else {
            return (1.0, 0.0);
        };
        let t = crate::motion::progress(at.elapsed().as_secs_f32(), 0.26);
        if t >= 1.0 {
            f.section_at = None;
            return (1.0, 0.0);
        }
        (0.15 + 0.85 * t, 16.0 * (1.0 - t))
    })
}

/// The next card's slot in this frame's cascade. Cards are drawn in order, so a
/// counter is enough and stays stable while the grid is scrolled.
pub fn next_card() -> usize {
    FX.with(|f| {
        let mut f = f.borrow_mut();
        let i = f.card_n;
        f.card_n += 1;
        i
    })
}

/// A card's arrival, staggered by its index so a grid cascades in.
pub fn card(index: usize) -> f32 {
    if !crate::motion::enabled() {
        return 1.0;
    }
    FX.with(|f| {
        let f = f.borrow();
        let Some(born) = f.born else { return 1.0 };
        // The whole cascade takes 0.55s; the last card starts 30% in.
        crate::motion::stagger(index, 12, born.elapsed().as_secs_f32() / 0.55, 0.30)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view(w: f32, h: f32) -> Rect {
        Rect::from_min_size(Pos2::ZERO, egui::vec2(w, h))
    }

    #[test]
    fn a_short_landscape_phone_scales_down_not_off() {
        let phone = Metrics::of(view(740.0, 360.0));
        let tablet = Metrics::of(view(1280.0, 800.0));
        assert!(phone.scale < tablet.scale);
        assert!(phone.scale >= 0.78, "must stay readable");
        assert!(phone.nav_w < tablet.nav_w);
        assert!(phone.top_h < tablet.top_h);
        // Chrome must not eat the screen on the smallest case.
        assert!(phone.nav_w + phone.pad * 2.0 < 740.0 * 0.5);
    }

    #[test]
    fn columns_fit_the_space_that_is_left() {
        for (w, h) in [(740.0, 360.0), (960.0, 440.0), (1280.0, 800.0), (1920.0, 1080.0)] {
            let m = Metrics::of(view(w, h));
            assert!(m.columns >= 2, "one column wastes a landscape screen");
            let used = m.card_w * m.columns as f32 + m.gap * (m.columns as f32 - 1.0);
            let avail = w - m.nav_w - m.pad * 2.0;
            assert!(used <= avail + 1.0, "{w}x{h}: {used} > {avail}");
            assert!(m.card_w >= 120.0);
        }
    }

    #[test]
    fn a_tiny_viewport_still_produces_a_usable_layout() {
        let m = Metrics::of(view(100.0, 80.0));
        assert!(m.scale >= 0.78);
        assert!(m.card_w >= 120.0);
        assert!(m.columns >= 2);
        assert!(m.title > m.body && m.body > m.small);
    }

    #[test]
    fn type_scale_follows_the_layout_scale() {
        let small = Metrics::of(view(740.0, 360.0));
        let big = Metrics::of(view(1600.0, 1000.0));
        assert!(small.title < big.title);
        assert!(small.nav_row < big.nav_row);
    }

    #[test]
    fn the_pill_travels_instead_of_teleporting() {
        let _guard = crate::motion::test_support::toggle_guard();
        let was = crate::motion::enabled();
        crate::motion::test_support::set_enabled(true);
        let c = Context::default();
        end();
        let first = Rect::from_min_size(Pos2::new(0.0, 100.0), egui::vec2(180.0, 34.0));
        let second = Rect::from_min_size(Pos2::new(0.0, 200.0), egui::vec2(180.0, 34.0));
        let a = nav_pill(&c, Some(first)).unwrap();
        assert_eq!(a.min.y, 100.0, "the first frame seeds the pill");
        let b = nav_pill(&c, Some(second)).unwrap();
        assert!(b.min.y > 100.0 && b.min.y < 200.0, "must be between, got {}", b.min.y);
        crate::motion::test_support::set_enabled(was);
        end();
    }

    #[test]
    fn motion_off_snaps_the_pill_and_the_section() {
        let _guard = crate::motion::test_support::toggle_guard();
        let was = crate::motion::enabled();
        crate::motion::test_support::set_enabled(false);
        let c = Context::default();
        end();
        let r = Rect::from_min_size(Pos2::new(0.0, 140.0), egui::vec2(180.0, 34.0));
        assert_eq!(nav_pill(&c, Some(r)).unwrap().min.y, 140.0);
        assert_eq!(section(&c, "home"), (1.0, 0.0));
        assert_eq!(section(&c, "recent"), (1.0, 0.0));
        assert_eq!(card(7), 1.0);
        crate::motion::test_support::set_enabled(was);
        end();
    }
}
