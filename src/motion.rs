//! UI motion: the app's animation layer.
//!
//! Design goals, in order: **fluid**, **cheap**, **optional**.
//!
//! - *Fluid*: short durations (90-260 ms) with an ease-out curve, so a control
//!   reacts immediately and settles softly. Entrances get a barely-there
//!   overshoot, which is what reads as "professional" rather than "bouncy".
//! - *Cheap*: no threads, no timers, no per-frame allocation and no retained
//!   scene graph. Every animation is one `f32` in egui's own animation map,
//!   driven by the frame's timestamp. egui asks for a redraw **only while a
//!   value is still moving**, so an idle screen schedules no extra frames and
//!   costs no extra battery. Nothing here runs when nothing is changing.
//! - *Optional*: `Settings > Interface > Interface animations` (or
//!   `RUSTUDIO_ANIMATIONS=0`) turns the whole layer off. Disabled, every helper
//!   returns its target immediately and never touches the animation map, so
//!   the UI is instant and allocation-free.
//!
//! Two layers work together:
//!
//! 1. `theme::apply_to_egui` sets `Style::animation_time`, which makes **every**
//!    standard egui widget (buttons, checkboxes, sliders, collapsible headers,
//!    menus, dock tabs) cross-fade between its inactive/hovered/active visuals.
//!    That is egui's built-in interpolation, so it is free of extra code here.
//! 2. This module adds the app-level motion egui does not do on its own: cards
//!    that lift on hover, windows and modals that fade and rise in, tab
//!    indicators that slide, toasts, and the startup entrance.
//!
//! ```ignore
//! let t = motion::hover(ui.ctx(), resp.id, resp.hovered());
//! let bg = motion::mix(pal.card, pal.card_hover, t);
//! let r = motion::lift(rect, t, 2.0);
//! ```

use std::sync::atomic::{AtomicBool, Ordering};

use egui::{Color32, Context, Id, Rect};

/// Hover / focus feedback: the fastest tier, so it never feels laggy.
pub const HOVER: f32 = 0.11;
/// Press feedback and small state flips.
pub const PRESS: f32 = 0.09;
/// Cards, tabs, rows: a touch slower so the movement is readable.
pub const CARD: f32 = 0.16;
/// Windows, modals, panels appearing.
pub const WINDOW: f32 = 0.22;
/// The startup entrance, the one place a longer beat is welcome.
pub const ENTER: f32 = 0.42;

static ENABLED: AtomicBool = AtomicBool::new(true);

/// Re-reads the user's preference. Called once per frame (a single lock read),
/// never per widget.
pub fn refresh() {
    ENABLED.store(
        rustudio_core::rustudio_settings::ui_animations(),
        Ordering::Relaxed,
    );
}

/// Whether motion is on. When off, every helper below is a no-op passthrough.
pub fn enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

/// The duration to hand egui's own widget interpolation (`Style::animation_time`).
pub fn widget_animation_time() -> f32 {
    if enabled() { HOVER } else { 0.0 }
}

/// Ease-out cubic: quick to react, soft to land.
fn out_cubic(t: f32) -> f32 {
    let u = 1.0 - t.clamp(0.0, 1.0);
    1.0 - u * u * u
}

/// Ease-out with a ~2% overshoot, for entrances only. Subtle on purpose.
fn out_back(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    let u = t - 1.0;
    let s = 0.9;
    1.0 + (s + 1.0) * u * u * u + s * u * u
}

/// Animate towards `target` over `secs`. Returns `target` instantly when motion
/// is off or `secs` is zero.
pub fn value(ctx: &Context, id: Id, target: f32, secs: f32) -> f32 {
    if !enabled() || secs <= 0.0 {
        return target;
    }
    ctx.animate_value_with_time(id, target, secs)
}

/// 0.0 -> 1.0 while `on`, eased. The workhorse for hover/presence.
fn bool_eased(ctx: &Context, id: Id, on: bool, secs: f32, ease: fn(f32) -> f32) -> f32 {
    if !enabled() || secs <= 0.0 {
        return if on { 1.0 } else { 0.0 };
    }
    ctx.animate_bool_with_time_and_easing(id, on, secs, ease)
}

/// Hover progress for a control (0 = resting, 1 = fully hovered).
pub fn hover(ctx: &Context, id: Id, hovered: bool) -> f32 {
    bool_eased(ctx, id, hovered, HOVER, out_cubic)
}

/// Press progress for a control (0 = released, 1 = fully pressed).
pub fn press(ctx: &Context, id: Id, pressed: bool) -> f32 {
    bool_eased(ctx, id, pressed, PRESS, out_cubic)
}

/// Presence of something that appears/disappears (window, modal, toast).
/// Slight overshoot on the way in, plain ease on the way out.
pub fn presence(ctx: &Context, id: Id, open: bool) -> f32 {
    bool_eased(ctx, id, open, WINDOW, out_back)
}

/// Ease-out cubic applied to an already-normalised progress (0..1).
pub fn ease_out(t: f32) -> f32 {
    out_cubic(t)
}

/// Time-based entrance progress, for anything that knows when it appeared.
///
/// egui's animation map returns the target on the very first call, so it cannot
/// animate a *first* appearance. Driving an entrance from an `Instant` instead
/// needs no retained state at all: no map entry, no seeding frame, and the
/// caller simply stops asking for redraws once the value reaches 1.
pub fn progress(elapsed_secs: f32, dur: f32) -> f32 {
    if !enabled() || dur <= 0.0 {
        return 1.0;
    }
    out_cubic((elapsed_secs / dur).clamp(0.0, 1.0))
}

/// True while a time-based entrance still needs frames.
pub fn settling(elapsed_secs: f32, dur: f32) -> bool {
    enabled() && elapsed_secs < dur
}

// ------------------------------------------------------------------ paint helpers
//
// All of these are pure arithmetic: no allocation, no painter state.

/// Linear blend between two colours (`t` = 0 gives `a`, 1 gives `b`).
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    if t <= 0.0 {
        return a;
    }
    if t >= 1.0 {
        return b;
    }
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()), l(a.a(), b.a()))
}

/// Multiply a colour's alpha, for fades.
pub fn fade(c: Color32, t: f32) -> Color32 {
    c.gamma_multiply(t.clamp(0.0, 1.0))
}

/// Raise a rect by `px` as `t` goes 0 -> 1 (the card "lift" on hover).
pub fn lift(r: Rect, t: f32, px: f32) -> Rect {
    r.translate(egui::vec2(0.0, -px * t.clamp(0.0, 1.0)))
}

/// Shift a rect down by `px` while `t` is 0, settling at `t` = 1 (entrance rise).
pub fn rise(r: Rect, t: f32, px: f32) -> Rect {
    r.translate(egui::vec2(0.0, px * (1.0 - t.clamp(0.0, 1.0))))
}

/// Scale a rect about its centre (`s` = 1 leaves it untouched).
pub fn scale(r: Rect, s: f32) -> Rect {
    Rect::from_center_size(r.center(), r.size() * s)
}

/// A press "squeeze": 1.0 resting, slightly smaller while pressed.
pub fn press_scale(pressed: f32) -> f32 {
    1.0 - 0.035 * pressed.clamp(0.0, 1.0)
}

/// Entrance scale paired with [`presence`]: starts a hair small, settles at 1.
pub fn presence_scale(t: f32) -> f32 {
    0.97 + 0.03 * t.clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn easing_endpoints_are_exact() {
        for f in [out_cubic, out_back] {
            assert!((f(0.0) - 0.0).abs() < 1e-6, "start");
            assert!((f(1.0) - 1.0).abs() < 1e-6, "end");
        }
    }

    #[test]
    fn ease_out_is_front_loaded() {
        // Half way through the clock, most of the distance is already covered.
        assert!(out_cubic(0.5) > 0.8);
    }

    #[test]
    fn overshoot_is_subtle() {
        let peak = (0..=100).map(|i| out_back(i as f32 / 100.0)).fold(0.0_f32, f32::max);
        assert!(peak > 1.0 && peak < 1.05, "peak {peak}");
    }

    #[test]
    fn mix_clamps_and_matches_endpoints() {
        let a = Color32::from_rgb(10, 20, 30);
        let b = Color32::from_rgb(200, 100, 50);
        assert_eq!(mix(a, b, 0.0), a);
        assert_eq!(mix(a, b, 1.0), b);
        assert_eq!(mix(a, b, -1.0), a);
        assert_eq!(mix(a, b, 2.0), b);
    }

    #[test]
    fn lift_and_rise_are_inverse_at_rest() {
        let r = Rect::from_min_size(egui::pos2(0.0, 10.0), egui::vec2(5.0, 5.0));
        assert_eq!(lift(r, 0.0, 3.0), r);
        assert_eq!(rise(r, 1.0, 3.0), r);
        assert_eq!(lift(r, 1.0, 3.0).min.y, 7.0);
        assert_eq!(rise(r, 0.0, 3.0).min.y, 13.0);
    }

    #[test]
    fn disabled_motion_is_a_passthrough() {
        let was = enabled();
        ENABLED.store(false, Ordering::Relaxed);
        let ctx = Context::default();
        assert_eq!(value(&ctx, Id::new("m"), 0.25, WINDOW), 0.25);
        assert_eq!(hover(&ctx, Id::new("m"), true), 1.0);
        assert_eq!(hover(&ctx, Id::new("m"), false), 0.0);
        assert_eq!(presence(&ctx, Id::new("m"), true), 1.0);
        assert_eq!(widget_animation_time(), 0.0);
        ENABLED.store(was, Ordering::Relaxed);
    }
}
