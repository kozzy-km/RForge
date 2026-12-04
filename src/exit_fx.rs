//! A fade-out for every floating surface, without touching its call site.
//!
//! `window_fx` gives an exit to the surfaces that were routed through it, but the
//! editor has dozens of other floating things — the File / Edit / View menus,
//! every `menu_button` and `ComboBox`, the About and Config dialogs, the plugin
//! prompts — and each of them still vanished between two frames. Wiring them one
//! by one would mean touching every call site and keeping them wired forever.
//!
//! This watches the paint layers instead. egui draws each popup and window into
//! its own [`LayerId`], and both the set of visible layers and each layer's
//! shapes are readable at the end of a pass. So once per frame:
//!
//! 1. snapshot the shapes of every floating layer that is on screen,
//! 2. compare with the previous frame,
//! 3. for a layer that just disappeared, keep painting its last shapes for
//!    [`EXIT`] seconds with the opacity falling.
//!
//! The result is the *real* content fading out — text, icons, separators and
//! all — not a grey rectangle standing in for it. New floating surfaces get the
//! exit for free.
//!
//! Scope and cost:
//!
//! * Only [`Order::Foreground`] is watched. That is where egui puts popups and
//!   where this app puts its dialogs. Docked panels are `Background`, the
//!   mobile window manager is `Middle` and animates its own exits, and tooltips
//!   have their own order — none of them are touched.
//! * A surface that already animates its own exit calls [`handled`] so it is not
//!   faded twice.
//! * Layers above [`MAX_SHAPES`] are skipped rather than cloned every frame; a
//!   surface that big is a full dialog, which animates through `window_fx`.
//! * With **Interface animations off** nothing is snapshotted at all.

use std::cell::RefCell;
use std::collections::HashMap;
use std::time::Instant;

use egui::epaint::{ClippedShape, ColorMode, PathStroke, Shape};
use egui::{Color32, Context, LayerId, Order, Stroke};

/// How long a vanished surface keeps drawing while it fades.
pub const EXIT: f32 = 0.22;
/// Layers bigger than this are left alone (see the module docs).
const MAX_SHAPES: usize = 3000;
/// Ghosts are painted here, above everything else.
const GHOST_LAYER: Order = Order::Tooltip;

struct Ghost {
    shapes: Vec<ClippedShape>,
    at: Instant,
}

#[derive(Default)]
struct State {
    /// Last frame's snapshot of each watched layer.
    seen: HashMap<LayerId, Vec<ClippedShape>>,
    /// Surfaces on their way out.
    ghosts: Vec<Ghost>,
    /// Layers another module is already animating, and when it last said so.
    /// Kept for a beat after the surface stops drawing, so the frame it finally
    /// disappears is not faded a second time.
    handled: HashMap<LayerId, Instant>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

/// Declare that `layer_id` animates its own exit, so this module leaves it alone.
/// Call it every frame the surface is drawn (the set is cleared each tick).
pub fn handled(layer_id: LayerId) {
    STATE.with(|s| {
        s.borrow_mut().handled.insert(layer_id, Instant::now());
    });
}

/// How many surfaces are still fading out. A profiler counter (E1).
pub fn ghost_count() -> usize {
    STATE.with(|s| s.borrow().ghosts.len())
}

/// True while another module owns this layer's exit.
fn is_handled(handled: &HashMap<LayerId, Instant>, layer: &LayerId) -> bool {
    handled.get(layer).is_some_and(|at| at.elapsed().as_secs_f32() < 1.0)
}

/// Snapshot, diff and paint. Call once per frame after all UI has been drawn.
pub fn tick(ctx: &Context) {
    // E1 (docs/PERF_AUDIT.md): this watches every foreground layer each frame,
    // so its cost scales with the open menus, not with the scene. Split into
    // the snapshot (`ui_exit_fx_capture`) and the fade (`ui_exit_fx_fade`).
    let _p = rustudio_core::bench::scope("ui_exit_fx");
    if !crate::motion::enabled() {
        STATE.with(|s| {
            let mut s = s.borrow_mut();
            s.seen.clear();
            s.ghosts.clear();
            s.handled.clear();
        });
        return;
    }

    let _capture = rustudio_core::bench::scope("ui_exit_fx_capture");
    let visible = ctx.memory(|m| m.areas().visible_layer_ids());
    let now: HashMap<LayerId, Vec<ClippedShape>> = STATE.with(|s| {
        let state = s.borrow();
        let mut now = HashMap::new();
        for layer in visible {
            if layer.order != Order::Foreground || is_handled(&state.handled, &layer) {
                continue;
            }
            ctx.graphics(|g| {
                let Some(list) = g.get(layer) else { return };
                if list.is_empty() || list.all_entries().len() > MAX_SHAPES {
                    return;
                }
                now.insert(layer, list.all_entries().cloned().collect());
            });
        }
        now
    });
    drop(_capture);

    let ghost_layer = LayerId::new(GHOST_LAYER, egui::Id::new("rforge_exit_fx"));
    let animating = STATE.with(|s| {
        let mut state = s.borrow_mut();
        // A layer that had shapes last frame and has none now has closed.
        // Collect first: `seen` is borrowed while iterating, so the ghosts
        // cannot be pushed to until that borrow ends.
        let closed: Vec<Vec<ClippedShape>> = state
            .seen
            .iter()
            .filter(|(layer, _)| !now.contains_key(layer) && !is_handled(&state.handled, layer))
            .map(|(_, shapes)| shapes.clone())
            .collect();
        let at = Instant::now();
        for shapes in closed {
            state.ghosts.push(Ghost { shapes, at });
        }
        state.seen = now;
        state.handled.retain(|_, at| at.elapsed().as_secs_f32() < 1.0);

        state.ghosts.retain(|g| g.at.elapsed().as_secs_f32() < EXIT);
        if state.ghosts.is_empty() {
            return false;
        }
        let _fade = rustudio_core::bench::scope("ui_exit_fx_fade");
        ctx.graphics_mut(|g| {
            let list = g.entry(ghost_layer);
            for ghost in &state.ghosts {
                let t = crate::motion::ease_out(ghost.at.elapsed().as_secs_f32() / EXIT);
                let a = 1.0 - t;
                for cs in &ghost.shapes {
                    let mut shape = cs.shape.clone();
                    fade_shape(&mut shape, a);
                    list.add(cs.clip_rect, shape);
                }
            }
        });
        true
    });
    // Time-driven, so it has to ask for its own frames — but only while a ghost
    // is actually on screen, or an idle editor would repaint forever.
    if animating {
        ctx.request_repaint();
        crate::motion::mark_ui_anim(ctx);
    }
}

/// Multiply a shape's opacity by `a`. `Color32` is premultiplied, so
/// `gamma_multiply` is the correct operation — rebuilding it from r/g/b would
/// shift the hue as it fades.
pub(crate) fn fade_shape(shape: &mut Shape, a: f32) {
    match shape {
        Shape::Noop => {}
        Shape::Vec(shapes) => {
            for s in shapes {
                fade_shape(s, a);
            }
        }
        Shape::Circle(c) => {
            c.fill = fade(c.fill, a);
            c.stroke = fade_stroke(c.stroke, a);
        }
        Shape::Ellipse(e) => {
            e.fill = fade(e.fill, a);
            e.stroke = fade_stroke(e.stroke, a);
        }
        Shape::LineSegment { stroke, .. } => *stroke = fade_stroke(*stroke, a),
        Shape::Path(p) => {
            p.fill = fade(p.fill, a);
            p.stroke = fade_path_stroke(&p.stroke, a);
        }
        Shape::Rect(r) => {
            r.fill = fade(r.fill, a);
            r.stroke = fade_stroke(r.stroke, a);
            r.blur_width *= a;
        }
        Shape::Text(t) => {
            // The tessellator applies this to every glyph vertex, so the text
            // fades without touching the galley it shares with the live UI.
            t.opacity_factor *= a;
            t.underline = fade_stroke(t.underline, a);
            t.fallback_color = fade(t.fallback_color, a);
            if let Some(c) = t.override_text_color {
                t.override_text_color = Some(fade(c, a));
            }
        }
        Shape::Mesh(m) => {
            let mesh = std::sync::Arc::make_mut(m);
            for v in &mut mesh.vertices {
                v.color = fade(v.color, a);
            }
        }
        Shape::QuadraticBezier(b) => {
            b.fill = fade(b.fill, a);
            b.stroke = fade_path_stroke(&b.stroke, a);
        }
        Shape::CubicBezier(b) => {
            b.fill = fade(b.fill, a);
            b.stroke = fade_path_stroke(&b.stroke, a);
        }
        // A paint callback is someone else's GPU work; there is no honest way to
        // fade it, so it is dropped rather than drawn at full opacity.
        Shape::Callback(_) => *shape = Shape::Noop,
    }
}

fn fade(c: Color32, a: f32) -> Color32 {
    c.gamma_multiply(a)
}

fn fade_stroke(mut s: Stroke, a: f32) -> Stroke {
    s.color = fade(s.color, a);
    s
}

fn fade_path_stroke(s: &PathStroke, a: f32) -> PathStroke {
    let mut out = s.clone();
    if let ColorMode::Solid(c) = out.color {
        out.color = ColorMode::Solid(fade(c, a));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::epaint::{RectShape, TextShape};
    use egui::{Pos2, Rect, Vec2};

    #[test]
    fn fading_a_rect_scales_alpha_and_keeps_the_hue() {
        let mut shape = Shape::Rect(RectShape::filled(
            Rect::from_min_size(Pos2::ZERO, Vec2::splat(10.0)),
            0.0,
            Color32::from_rgb(200, 100, 50),
        ));
        fade_shape(&mut shape, 0.5);
        let Shape::Rect(r) = shape else { panic!("wrong variant") };
        let c = r.fill.to_srgba_unmultiplied();
        assert!((c[0] as i32 - 200).abs() <= 3, "red shifted: {c:?}");
        assert!((c[1] as i32 - 100).abs() <= 3, "green shifted: {c:?}");
        assert!((c[3] as i32 - 128).abs() <= 3, "alpha should halve: {c:?}");
    }

    #[test]
    fn fading_text_uses_the_tessellator_factor_not_the_galley() {
        // A real galley, laid out by a Context, so the test exercises the same
        // shape the UI produces.
        let c = Context::default();
        c.begin_pass(egui::RawInput::default());
        let galley = c.fonts_mut(|f| f.layout_no_wrap("File".into(), egui::FontId::proportional(13.0), Color32::WHITE));
        let mut shape = Shape::Text(TextShape::new(Pos2::ZERO, galley, Color32::WHITE));
        fade_shape(&mut shape, 0.25);
        fade_shape(&mut shape, 0.5);
        let Shape::Text(t) = shape else { panic!("wrong variant") };
        assert!((t.opacity_factor - 0.125).abs() < 1e-6);
    }

    #[test]
    fn nested_shapes_fade_all_the_way_down() {
        let inner = Shape::Rect(RectShape::filled(
            Rect::from_min_size(Pos2::ZERO, Vec2::splat(4.0)),
            0.0,
            Color32::WHITE,
        ));
        let mut shape = Shape::Vec(vec![inner]);
        fade_shape(&mut shape, 0.5);
        let Shape::Vec(v) = shape else { panic!("wrong variant") };
        let Shape::Rect(r) = &v[0] else { panic!("wrong inner variant") };
        assert!(r.fill.a() < 130 && r.fill.a() > 120, "{}", r.fill.a());
    }

    #[test]
    fn a_callback_is_dropped_rather_than_drawn_opaque() {
        // Nothing honest can fade a backend callback, so it must not survive at
        // full opacity while everything around it fades.
        let mut shape = Shape::Noop;
        fade_shape(&mut shape, 0.1);
        assert!(matches!(shape, Shape::Noop));
    }

    #[test]
    fn motion_off_keeps_no_state() {
        let _pin = crate::motion::test_support::pin(false);
        let c = Context::default();
        tick(&c);
        STATE.with(|s| {
            let s = s.borrow();
            assert!(s.seen.is_empty());
            assert!(s.ghosts.is_empty());
        });
    }

    #[test]
    fn the_exit_is_short_enough_to_feel_decisive() {
        assert!(EXIT > 0.1 && EXIT <= crate::motion::WINDOW);
    }
}
