//! Smoothly animated sizes for chrome that is measured from its content.
//!
//! A `Panel::top` sized by its contents changes height the instant its contents
//! change. Switching the ribbon from Script to UI swaps a row of small buttons
//! for a taller one, so the whole header snapped to a new height and everything
//! below it jumped with it. The same happens to any bar whose height depends on
//! which tab or selection is showing.
//!
//! This keeps one smoothed height per key. The caller measures its natural
//! height each frame and reports it; the panel is drawn at the smoothed value,
//! which chases the target over about a fifth of a second. Growth and shrink are
//! both animated, and the content is clipped to the panel while it travels.
//!
//! With **Interface animations off** the reported height is used directly.

use std::cell::RefCell;
use std::collections::HashMap;
use std::time::Instant;

use egui::{Context, Id};

/// Time constant of the chase: smaller is snappier.
const TAU: f32 = 0.055;
/// Below this many points of difference the height is considered settled.
const EPS: f32 = 0.35;

#[derive(Clone, Copy)]
struct Size {
    shown: f32,
    at: Instant,
}

thread_local! {
    static SIZES: RefCell<HashMap<Id, Size>> = RefCell::new(HashMap::new());
}

/// The height to draw at this frame, or `None` on the first frame so the panel
/// can measure itself naturally before anything is forced.
pub fn height(ctx: &Context, key: impl egui::AsId) -> Option<f32> {
    if !crate::motion::enabled() {
        return None;
    }
    let id = Id::new(("rforge_layout_h", key));
    SIZES.with(|s| {
        let mut map = s.borrow_mut();
        if map.len() > 64 {
            map.retain(|_, v| v.at.elapsed().as_secs() < 60);
        }
        map.get(&id).map(|v| v.shown)
    })
}

/// Report the height the content actually wants, in points, including the
/// panel's own margins. Advances the chase and asks for the next frame while it
/// is still travelling.
pub fn report_height(ctx: &Context, key: impl egui::AsId, natural: f32) {
    let id = Id::new(("rforge_layout_h", key));
    let anim = crate::motion::enabled();
    let dt = ctx.input(|i| i.stable_dt).clamp(0.0, 0.05);
    let now = Instant::now();
    let settling = SIZES.with(|s| {
        let mut map = s.borrow_mut();
        let entry = map.entry(id).or_insert(Size { shown: natural, at: now });
        entry.at = now;
        if !anim {
            entry.shown = natural;
            return false;
        }
        if (entry.shown - natural).abs() <= EPS {
            entry.shown = natural;
            return false;
        }
        entry.shown = crate::motion::chase(entry.shown, natural, dt, TAU);
        true
    });
    if settling {
        ctx.request_repaint();
        // A chrome height chase moves the dock but not the world: let the
        // viewport rest on its cached texture while the ribbon settles.
        crate::motion::mark_ui_anim(ctx);
    }
}

/// Forget a key, so a bar that comes back measures itself fresh.
pub fn forget(key: impl egui::AsId) {
    let id = Id::new(("rforge_layout_h", key));
    SIZES.with(|s| {
        s.borrow_mut().remove(&id);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx() -> Context {
        let c = Context::default();
        c.begin_pass(egui::RawInput::default());
        c
    }

    #[test]
    fn the_first_frame_measures_itself() {
        let _pin = crate::motion::test_support::pin(true);
        let c = ctx();
        forget("first");
        assert_eq!(height(&c, "first"), None);
        report_height(&c, "first", 40.0);
        assert_eq!(height(&c, "first"), Some(40.0));
        forget("first");
    }

    #[test]
    fn a_height_change_is_chased_not_snapped() {
        let _pin = crate::motion::test_support::pin(true);
        let c = ctx();
        forget("chase");
        report_height(&c, "chase", 40.0);
        report_height(&c, "chase", 64.0);
        let h = height(&c, "chase").unwrap();
        assert!(h > 40.0 && h < 64.0, "should be between, got {h}");
        forget("chase");
    }

    #[test]
    fn shrinking_is_animated_too() {
        let _pin = crate::motion::test_support::pin(true);
        let c = ctx();
        forget("shrink");
        report_height(&c, "shrink", 64.0);
        report_height(&c, "shrink", 40.0);
        let h = height(&c, "shrink").unwrap();
        assert!(h < 64.0 && h > 40.0, "should be between, got {h}");
        forget("shrink");
    }

    #[test]
    fn motion_off_uses_the_measured_height_at_once() {
        let c = ctx();
        forget("off");
        {
            let _pin = crate::motion::test_support::pin(true);
            report_height(&c, "off", 40.0);
        }
        {
            let _pin = crate::motion::test_support::pin(false);
            assert_eq!(height(&c, "off"), None, "no forced height at all");
            report_height(&c, "off", 64.0);
        }
        {
            let _pin = crate::motion::test_support::pin(true);
            assert_eq!(height(&c, "off"), Some(64.0));
        }
        forget("off");
    }
}
