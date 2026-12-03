//! First-launch setup wizard: a large floating welcome window.
//!
//! Shown once, after the Bootstrapper has finished downloading assets (so the
//! person never waits on a network fetch behind it), and before the Start Page.
//! Three steps, each with a live animated preview:
//!
//! 1. **Theme** - pick the app's look. Applies immediately, like the language
//!    picker, so the wizard itself previews the choice.
//! 2. **Screen size** - the DPI / UI-scale quick adjustment. Previewed in the
//!    mock-up and committed when leaving the step, so dragging the slider never
//!    re-lays-out the window under the finger.
//! 3. **Mouse and touchpad** - the on-screen pointer: on/off, sensitivity,
//!    scroll speed and the touch gestures. Applies immediately.
//!
//! **Back** / **Next** walk the steps, **Skip** leaves at any point, and the last
//! step's button reads **Finish**. Completing or skipping persists
//! `welcome_done`, so later launches go straight to the Start Page.
//!
//! Everything here is painter arithmetic: the previews hold no textures, no
//! retained scene graph and no per-frame growth. They animate only while the
//! window is open, and stop asking for frames when motion is switched off.

use std::time::Instant;

use egui::{Color32, CornerRadius, FontId, Pos2, Rect, RichText, Sense, Stroke, Vec2};
use rustudio_core::i18n::t;
use rustudio_core::rustudio_settings as rs;

use crate::motion;
use crate::studio_ui::theme::{self, ThemePalette};

/// How long the page slide takes.
const PAGE_SECS: f32 = 0.26;
const STEPS: usize = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WelcomeAction {
    None,
    Finished,
}

/// One built-in theme offered on step 1.
struct ThemeChoice {
    id: &'static str,
    label: &'static str,
    palette: ThemePalette,
    /// Shown as a badge on the recommended entry.
    default: bool,
}

fn theme_choices() -> Vec<ThemeChoice> {
    let mut v = vec![
        ThemeChoice { id: "creator", label: "Creator", palette: theme::creator_palette(), default: true },
        ThemeChoice { id: "studio", label: "Studio", palette: theme::studio_palette(), default: false },
        ThemeChoice { id: "dark", label: "Dark", palette: theme::dark_palette(), default: false },
        ThemeChoice { id: "light", label: "Light", palette: theme::light_palette(), default: false },
    ];
    if theme::is_christmas_season() {
        v.push(ThemeChoice {
            id: "christmas",
            label: "Christmas",
            palette: theme::christmas_palette(),
            default: false,
        });
    }
    v
}

pub struct Welcome {
    active: bool,
    page: usize,
    opened_at: Instant,
    /// When the current page appeared, for the slide/fade between steps.
    page_at: Instant,
    /// +1 when moving forward, -1 when moving back (slide direction).
    dir: f32,
    /// Step 2 draft: `None` means Auto (let the display DPI decide).
    scale_auto: bool,
    scale_pct: f32,
}

impl Default for Welcome {
    fn default() -> Self {
        Self::start()
    }
}

impl Welcome {
    /// Builds the wizard. Inert once it has been completed or skipped.
    pub fn start() -> Self {
        let now = Instant::now();
        let saved = rs::ui_scale();
        Self {
            active: !rs::welcome_done(),
            page: 0,
            opened_at: now,
            page_at: now,
            dir: 1.0,
            scale_auto: saved.is_none(),
            scale_pct: saved.map(|s| s * 100.0).unwrap_or(100.0),
        }
    }

    /// A wizard that never shows (tests, harnesses, forced runs).
    pub fn hidden() -> Self {
        let mut w = Self::start();
        w.active = false;
        w
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    /// Writes the step-2 draft. The other steps already applied live.
    fn commit_scale(&self) {
        rs::set_ui_scale(if self.scale_auto {
            None
        } else {
            Some(self.scale_pct / 100.0)
        });
    }

    fn finish(&mut self) -> WelcomeAction {
        self.commit_scale();
        rs::set_welcome_done(true);
        self.active = false;
        WelcomeAction::Finished
    }

    fn go(&mut self, page: usize) {
        self.commit_scale();
        self.dir = if page > self.page { 1.0 } else { -1.0 };
        self.page = page.min(STEPS - 1);
        self.page_at = Instant::now();
    }

    /// Renders the floating window. Returns [`WelcomeAction::Finished`] once the
    /// person finishes or skips it.
    pub fn show(&mut self, ctx: &egui::Context) -> WelcomeAction {
        if !self.active {
            return WelcomeAction::None;
        }

        let elapsed = self.opened_at.elapsed().as_secs_f32();
        let enter = motion::progress(elapsed, motion::WINDOW);
        // The previews are ambient, so keep frames coming while the window is
        // open. With motion off they render one static pose and stop.
        if motion::enabled() {
            ctx.request_repaint();
        }

        let pal = theme::current();
        let screen = ctx.content_rect();
        let mut action = WelcomeAction::None;

        // Page slide: settles to 0, so the resting layout is exact.
        let page_t = motion::progress(self.page_at.elapsed().as_secs_f32(), PAGE_SECS);
        let slide = (1.0 - page_t) * 26.0 * self.dir;

        // Most of the screen, but never larger than it (short landscape phones).
        let card_w = (screen.width() * 0.94).clamp(200.0, 1000.0).min(screen.width());
        let card_h = (screen.height() * 0.92).clamp(240.0, 760.0).min(screen.height());
        let card = motion::rise(
            Rect::from_center_size(screen.center(), Vec2::new(card_w, card_h)),
            enter,
            14.0,
        );

        egui::Area::new(egui::Id::new("rforge_welcome"))
            .fixed_pos(screen.min)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                ui.set_min_size(screen.size());
                ui.set_max_size(screen.size());

                // Dim the app behind and swallow every pointer event, so the
                // window behaves like a modal even though it floats.
                let back = ui.allocate_rect(screen, Sense::click_and_drag());
                ui.painter()
                    .rect_filled(back.rect, 0.0, motion::fade(pal.overlay_scrim, enter));

                let p = ui.painter().clone();
                let shadow = egui::epaint::Shadow {
                    offset: [0, 10],
                    blur: 34,
                    spread: 0,
                    color: motion::fade(Color32::from_black_alpha(140), enter),
                };
                p.add(shadow.as_shape(card, CornerRadius::same(16)));
                p.rect_filled(card, CornerRadius::same(16), motion::fade(pal.popup_bg, enter));
                p.rect_stroke(
                    card,
                    CornerRadius::same(16),
                    Stroke::new(1.0, motion::fade(pal.border_strong, enter)),
                    egui::StrokeKind::Inside,
                );
                // A thin hero rule along the top edge, wiping in.
                let rule = Rect::from_min_size(card.min, Vec2::new(card.width() * enter, 2.0));
                p.rect_filled(rule, CornerRadius::same(16), pal.accent_hero);

                let pad = if card.width() < 420.0 { 14.0 } else { 22.0 };
                let inner = card.shrink2(Vec2::new(pad, pad + 4.0));

                ui.scope_builder(egui::UiBuilder::new().max_rect(inner), |ui| {
                    ui.set_width(inner.width());
                    ui.set_max_width(inner.width());
                    ui.multiply_opacity(enter);
                    ui.spacing_mut().item_spacing.y = 8.0;

                    if self.header(ui, inner.width(), &pal) {
                        action = self.finish();
                        return;
                    }

                    ui.add_space(4.0);
                    step_rail(ui, self.page, inner.width(), &pal);
                    ui.add_space(6.0);
                    ui.painter().hline(
                        inner.x_range(),
                        ui.cursor().min.y,
                        Stroke::new(1.0, pal.divider),
                    );
                    ui.add_space(8.0);

                    // ---- body: preview + controls ----
                    // The footer is anchored to the bottom of the card, so the
                    // body takes whatever is left and never claims more.
                    let footer_h = 52.0;
                    let body_h = (ui.available_height() - footer_h).max(0.0);
                    let body = Rect::from_min_size(ui.cursor().min, Vec2::new(inner.width(), body_h));
                    let wide = body.width() >= 680.0;

                    let (preview_r, controls_r) = if wide {
                        let pw = (body.width() * 0.52).floor();
                        (
                            Rect::from_min_size(body.min, Vec2::new((pw - 12.0).max(0.0), body.height())),
                            Rect::from_min_max(
                                Pos2::new(body.min.x + pw + 4.0, body.min.y),
                                body.max,
                            ),
                        )
                    } else {
                        // Never let the preview eat the controls on a short
                        // screen: cap it at 55% of the body, however small.
                        let ph = (body.height() * 0.40)
                            .clamp(90.0, 240.0)
                            .min(body.height() * 0.55);
                        (
                            Rect::from_min_size(body.min, Vec2::new(body.width(), ph)),
                            Rect::from_min_max(
                                Pos2::new(body.min.x, (body.min.y + ph + 10.0).min(body.max.y)),
                                body.max,
                            ),
                        )
                    };

                    // Preview panel, sliding with the page change.
                    let pv = preview_r.translate(Vec2::new(slide, 0.0));
                    let pp = ui.painter().with_clip_rect(preview_r);
                    pp.rect_filled(pv, CornerRadius::same(12), pal.panel_alt);
                    pp.rect_stroke(
                        pv,
                        CornerRadius::same(12),
                        Stroke::new(1.0, pal.border_subtle),
                        egui::StrokeKind::Inside,
                    );
                    let label = t("Preview");
                    pp.text(
                        Pos2::new(pv.min.x + 10.0, pv.min.y + 12.0),
                        egui::Align2::LEFT_CENTER,
                        label,
                        FontId::proportional(10.0),
                        pal.text_dim,
                    );
                    let stage = Rect::from_min_max(
                        Pos2::new(pv.min.x + 10.0, pv.min.y + 24.0),
                        Pos2::new(pv.max.x - 10.0, pv.max.y - 10.0),
                    );
                    let zoom = if self.scale_auto { 1.0 } else { self.scale_pct / 100.0 };
                    match self.page {
                        0 => paint_mini_studio(&pp.with_clip_rect(stage), stage, &pal, elapsed, 1.0),
                        1 => paint_mini_studio(&pp.with_clip_rect(stage), stage, &pal, elapsed, zoom),
                        _ => paint_pointer_demo(&pp.with_clip_rect(stage), stage, &pal, elapsed),
                    }
                    // Advance the layout past the reserved preview area.
                    ui.allocate_rect(body, Sense::hover());

                    // Controls, in their own rect so the preview never overlaps.
                    // Clipped to the resting rect while the content slides in.
                    ui.scope_builder(egui::UiBuilder::new().max_rect(controls_r), |ui| {
                        ui.set_clip_rect(controls_r);
                        ui.scope_builder(
                            egui::UiBuilder::new()
                                .max_rect(controls_r.translate(Vec2::new(slide, 0.0)))
                                .layout(egui::Layout::top_down(egui::Align::Min)),
                            |ui| {
                                ui.set_width(controls_r.width());
                                ui.set_max_width(controls_r.width());
                                ui.multiply_opacity(page_t);
                                match self.page {
                                    0 => self.page_theme(ui, &pal),
                                    1 => self.page_scale(ui, &pal),
                                    _ => self.page_pointer(ui, &pal),
                                }
                            },
                        );
                    });

                    // ---- footer ----
                    let fr = Rect::from_min_max(
                        Pos2::new(inner.min.x, inner.max.y - footer_h + 8.0),
                        inner.max,
                    );
                    ui.scope_builder(egui::UiBuilder::new().max_rect(fr), |ui| {
                        ui.set_width(fr.width());
                        ui.add_space(6.0);
                        ui.painter().hline(
                            fr.x_range(),
                            ui.cursor().min.y - 4.0,
                            Stroke::new(1.0, pal.divider),
                        );
                        ui.add_space(4.0);
                        match self.footer(ui, fr.width(), &pal) {
                            Footer::Next => self.go(self.page + 1),
                            Footer::Back => self.go(self.page.saturating_sub(1)),
                            Footer::Finish => action = self.finish(),
                            Footer::Nothing => {}
                        }
                    });
                });
            });

        action
    }

    /// Logo, title, subtitle and the Skip button. Returns true when skipped.
    ///
    /// The Skip column is reserved at a fixed width first, so a long translated
    /// title can never squeeze the way out of the window.
    fn header(&mut self, ui: &mut egui::Ui, w: f32, pal: &ThemePalette) -> bool {
        let mut skipped = false;
        let compact = w < 460.0;
        let logo = if compact { 30.0 } else { 38.0 };
        let h = if compact { 34.0 } else { 46.0 };
        let skip_w = 72.0;
        let text_w = (w - skip_w - logo - 24.0).max(60.0);
        let subtitle = t("Three quick steps to set things up. You can change all of this later in Settings.");

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            ui.allocate_ui_with_layout(
                Vec2::new(logo, h),
                egui::Layout::centered_and_justified(egui::Direction::LeftToRight),
                |ui| {
                    crate::icons::logo(ui, logo);
                },
            );
            ui.allocate_ui_with_layout(
                Vec2::new(text_w, h),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_width(text_w);
                    ui.set_max_width(text_w);
                    ui.label(
                        RichText::new(t("Welcome to RForge"))
                            .size(if compact { 17.0 } else { 20.0 })
                            .strong()
                            .color(pal.text),
                    );
                    if !compact {
                        ui.add(
                            egui::Label::new(RichText::new(subtitle.clone()).size(11.5).color(pal.text_muted))
                                .wrap(),
                        );
                    }
                },
            );
            ui.allocate_ui_with_layout(
                Vec2::new(skip_w, h),
                egui::Layout::right_to_left(egui::Align::Center),
                |ui| {
                    if ghost_button(ui, &t("Skip"), pal) {
                        skipped = true;
                    }
                },
            );
        });
        if compact {
            ui.add_space(2.0);
            ui.add(egui::Label::new(RichText::new(subtitle).size(11.0).color(pal.text_muted)).wrap());
        }
        skipped
    }

    fn footer(&mut self, ui: &mut egui::Ui, w: f32, pal: &ThemePalette) -> Footer {
        let mut out = Footer::Nothing;
        let last = self.page + 1 == STEPS;
        ui.horizontal(|ui| {
            ui.set_min_height(34.0);
            if self.page > 0 {
                if ghost_button(ui, &t("Back"), pal) {
                    out = Footer::Back;
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let label = if last { t("Finish") } else { t("Next") };
                if hero_button(ui, &label, 108.0_f32.min(w * 0.4), pal) {
                    out = if last { Footer::Finish } else { Footer::Next };
                }
                // Step dots only when there is room; the rail already shows the
                // step, so dropping them on a narrow phone loses nothing.
                if w < 300.0 {
                    return;
                }
                ui.add_space(10.0);
                let (r, _) = ui.allocate_exact_size(Vec2::new(52.0, 20.0), Sense::hover());
                let p = ui.painter();
                for i in 0..STEPS {
                    let cx = r.min.x + 8.0 + i as f32 * 18.0;
                    let on = i == self.page;
                    let done = i < self.page;
                    let col = if on {
                        pal.accent_hero
                    } else if done {
                        pal.text_muted
                    } else {
                        pal.border_strong
                    };
                    let rad = if on { 4.5 } else { 3.0 };
                    p.circle_filled(Pos2::new(cx, r.center().y), rad, col);
                }
            });
        });
        out
    }

    // ------------------------------------------------------------------ step 1

    fn page_theme(&mut self, ui: &mut egui::Ui, pal: &ThemePalette) {
        page_heading(ui, &t("Choose your theme"), pal);
        page_hint(
            ui,
            &t("Pick the look of the whole app. The preview changes as you choose."),
            pal,
        );
        ui.add_space(8.0);
        egui::ScrollArea::vertical()
            .id_salt("welcome_theme_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 7.0;
                for c in theme_choices() {
                    let selected = theme::active_id().eq_ignore_ascii_case(c.id);
                    if theme_card(ui, &c, selected, pal).clicked() && !selected {
                        // Live preview, exactly like the first-launch language
                        // picker: the whole app (and this window) switches now.
                        theme::set_active(c.id);
                        theme::apply_to_egui(ui.ctx());
                    }
                }
            });
    }

    // ------------------------------------------------------------------ step 2

    fn page_scale(&mut self, ui: &mut egui::Ui, pal: &ThemePalette) {
        page_heading(ui, &t("Screen size"), pal);
        page_hint(
            ui,
            &t("Make the interface larger or smaller. Auto picks a size from your screen's DPI."),
            pal,
        );
        ui.add_space(10.0);

        let auto_label = t("Auto");
        if toggle_row(ui, &auto_label, self.scale_auto, pal) {
            self.scale_auto = !self.scale_auto;
        }
        ui.add_space(6.0);

        ui.add_enabled_ui(!self.scale_auto, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(t("Interface size")).size(12.0).color(pal.text_muted));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!("{}%", self.scale_pct.round() as u32))
                            .size(13.0)
                            .strong()
                            .color(if self.scale_auto { pal.text_dim } else { pal.accent_hero }),
                    );
                });
            });
            ui.add(
                egui::Slider::new(&mut self.scale_pct, 50.0..=200.0)
                    .show_value(false)
                    .step_by(5.0)
                    .integer(),
            );
            ui.add_space(4.0);
            chip_row(
                ui,
                &[("75", 75.0), ("100", 100.0), ("125", 125.0), ("150", 150.0)],
                if self.scale_auto { None } else { Some(self.scale_pct) },
                pal,
                |v| {
                    self.scale_pct = v;
                    self.scale_auto = false;
                },
            );
        });

        ui.add_space(10.0);
        note(ui, &t("The preview shows the new size. It applies when you continue."), pal);
    }

    // ------------------------------------------------------------------ step 3

    fn page_pointer(&mut self, ui: &mut egui::Ui, pal: &ThemePalette) {
        page_heading(ui, &t("Mouse and touchpad"), pal);
        page_hint(
            ui,
            &t("Turn the on-screen pointer on or off and tune how it moves."),
            pal,
        );
        ui.add_space(10.0);

        let on = rs::virtual_mouse_enabled();
        // Reuse the Settings labels so these rows stay translated with no new
        // catalogue entries.
        let main_label = t(rs::opt("virtual_mouse").label);
        if toggle_row(ui, &main_label, on, pal) {
            rs::set_virtual_mouse_enabled(!on);
        }
        ui.add_space(8.0);

        egui::ScrollArea::vertical()
            .id_salt("welcome_pointer_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.add_enabled_ui(on, |ui| {
                    ui.spacing_mut().item_spacing.y = 6.0;

                    choice_row(
                        ui,
                        &t("Sensitivity"),
                        &["0.5x", "0.75x", "1.0x", "1.25x", "1.5x", "2.0x"],
                        rs::virtual_mouse_sensitivity_id(),
                        pal,
                        |id| rs::set_virtual_mouse_sensitivity(id),
                    );
                    choice_row(
                        ui,
                        &t("Scroll speed"),
                        &["0.5x", "0.75x", "1.0x", "1.5x", "2.0x"],
                        rs::virtual_mouse_scroll_speed_id(),
                        pal,
                        |id| rs::set_virtual_mouse_scroll_speed(id),
                    );

                    ui.add_space(4.0);
                    for key in [
                        "virtual_mouse_tap_click",
                        "virtual_mouse_double_tap_drag",
                        "virtual_mouse_two_finger_rmb",
                        "virtual_mouse_natural_scroll",
                        "virtual_mouse_auto_hide",
                    ] {
                        let o = rs::opt(key);
                        let v = rs::shown(o) == rs::Shown::Bool(true);
                        if toggle_row(ui, &t(o.label), v, pal) {
                            rs::set_bool(key, !v);
                        }
                    }

                    ui.add_space(4.0);
                    let mut pct = rs::virtual_mouse_opacity_pct();
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(t("Pointer opacity")).size(12.0).color(pal.text_muted),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(
                                RichText::new(format!("{pct}%"))
                                    .size(12.5)
                                    .strong()
                                    .color(pal.accent_hero),
                            );
                        });
                    });
                    let lo = rs::VIRTUAL_MOUSE_OPACITY_MIN as f64;
                    let hi = rs::VIRTUAL_MOUSE_OPACITY_MAX as f64;
                    let mut f = pct as f64;
                    if ui
                        .add(egui::Slider::new(&mut f, lo..=hi).show_value(false).integer())
                        .changed()
                    {
                        pct = f.round() as u64;
                        rs::set_virtual_mouse_opacity_pct(pct);
                    }
                });
                if !on {
                    ui.add_space(8.0);
                    note(ui, &t("Turn on the pointer to adjust these."), pal);
                }
            });
    }
}

enum Footer {
    Nothing,
    Next,
    Back,
    Finish,
}

// ---------------------------------------------------------------- shared chrome

fn page_heading(ui: &mut egui::Ui, text: &str, pal: &ThemePalette) {
    ui.label(RichText::new(text).size(15.5).strong().color(pal.text));
}

fn page_hint(ui: &mut egui::Ui, text: &str, pal: &ThemePalette) {
    ui.add(egui::Label::new(RichText::new(text).size(11.5).color(pal.text_muted)).wrap());
}

fn note(ui: &mut egui::Ui, text: &str, pal: &ThemePalette) {
    ui.add(egui::Label::new(RichText::new(text).size(11.0).color(pal.text_dim)).wrap());
}

/// The 1-2-3 rail across the top of the body.
fn step_rail(ui: &mut egui::Ui, page: usize, w: f32, pal: &ThemePalette) {
    let labels = [t("Theme"), t("Display"), t("Pointer")];
    let compact = w < 430.0;
    let h = 30.0;
    let (r, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
    let p = ui.painter().clone();
    let cell = w / STEPS as f32;
    for (i, label) in labels.iter().enumerate() {
        let cr = Rect::from_min_size(
            Pos2::new(r.min.x + i as f32 * cell + 2.0, r.min.y),
            Vec2::new(cell - 4.0, h),
        );
        let on = i == page;
        let done = i < page;
        let bg = if on { pal.accent_soft } else { Color32::TRANSPARENT };
        let h_anim = motion::hover(ui.ctx(), egui::Id::new(("welcome_step", i)), on);
        p.rect_filled(
            cr,
            CornerRadius::same(8),
            motion::fade(bg, h_anim.max(if on { 1.0 } else { 0.0 })),
        );
        if on {
            p.rect_stroke(
                cr,
                CornerRadius::same(8),
                Stroke::new(1.0, pal.accent_hero),
                egui::StrokeKind::Inside,
            );
        }
        let badge = Rect::from_min_size(
            Pos2::new(cr.min.x + 8.0, cr.center().y - 8.0),
            Vec2::splat(16.0),
        );
        let badge_col = if on {
            pal.accent_hero
        } else if done {
            pal.success
        } else {
            pal.border_strong
        };
        p.rect_filled(badge, CornerRadius::same(8), badge_col);
        let glyph = if done { "\u{2713}" } else { "" };
        let num = if done { glyph.to_string() } else { format!("{}", i + 1) };
        p.text(
            badge.center(),
            egui::Align2::CENTER_CENTER,
            num,
            FontId::proportional(10.0),
            if on || done { pal.text_on_accent } else { pal.text_muted },
        );
        if !compact {
            p.text(
                Pos2::new(badge.max.x + 7.0, cr.center().y),
                egui::Align2::LEFT_CENTER,
                label.clone(),
                FontId::proportional(12.0),
                if on { pal.text } else { pal.text_muted },
            );
        }
    }
}

/// A theme row: name, badge and a four-swatch strip of that palette.
fn theme_card(
    ui: &mut egui::Ui,
    c: &ThemeChoice,
    selected: bool,
    pal: &ThemePalette,
) -> egui::Response {
    let w = ui.available_width();
    let (r0, resp) = ui.allocate_exact_size(Vec2::new(w, 54.0), Sense::click());
    let hv = motion::hover(ui.ctx(), resp.id.with("mv"), resp.hovered());
    let r = motion::lift(r0, hv, 2.0);
    let p = ui.painter().with_clip_rect(r0.expand(3.0));
    p.rect_filled(
        r,
        CornerRadius::same(10),
        motion::mix(pal.card, pal.card_hover, hv),
    );
    let stroke = if selected {
        Stroke::new(2.0, pal.accent_hero)
    } else {
        Stroke::new(1.0, motion::mix(pal.border, pal.border_strong, hv))
    };
    p.rect_stroke(r, CornerRadius::same(10), stroke, egui::StrokeKind::Inside);

    // Mini palette chip on the left: canvas + panel + accent + hero.
    let chip = Rect::from_min_size(Pos2::new(r.min.x + 10.0, r.center().y - 13.0), Vec2::new(38.0, 26.0));
    p.rect_filled(chip, CornerRadius::same(5), c.palette.canvas);
    let bar = Rect::from_min_size(chip.min, Vec2::new(chip.width(), 7.0));
    p.rect_filled(bar, CornerRadius::same(5), c.palette.bar);
    p.circle_filled(Pos2::new(chip.min.x + 10.0, chip.max.y - 8.0), 4.5, c.palette.accent);
    p.circle_filled(Pos2::new(chip.min.x + 24.0, chip.max.y - 8.0), 4.5, c.palette.accent_hero);
    p.rect_stroke(chip, CornerRadius::same(5), Stroke::new(1.0, pal.border), egui::StrokeKind::Inside);

    p.text(
        Pos2::new(chip.max.x + 12.0, r.center().y - 7.0),
        egui::Align2::LEFT_CENTER,
        t(c.label),
        FontId::proportional(13.0),
        pal.text,
    );
    let sub = if c.default {
        t("Default").into_owned()
    } else {
        theme::format_hex_color(c.palette.canvas)
    };
    p.text(
        Pos2::new(chip.max.x + 12.0, r.center().y + 9.0),
        egui::Align2::LEFT_CENTER,
        sub,
        FontId::proportional(10.5),
        if c.default { pal.accent_hero } else { pal.text_dim },
    );

    if selected {
        let cr = Rect::from_center_size(Pos2::new(r.max.x - 20.0, r.center().y), Vec2::splat(18.0));
        p.circle_filled(cr.center(), 9.0, pal.accent_hero);
        rustudio_engine::ti::paint(&p, cr.shrink(3.5), "check", pal.text_on_accent);
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

/// A label plus an animated switch. Returns true when clicked.
fn toggle_row(ui: &mut egui::Ui, label: &str, on: bool, pal: &ThemePalette) -> bool {
    let w = ui.available_width();
    let (r, resp) = ui.allocate_exact_size(Vec2::new(w, 30.0), Sense::click());
    let p = ui.painter().clone();
    let hv = motion::hover(ui.ctx(), resp.id.with("h"), resp.hovered());
    if hv > 0.0 {
        p.rect_filled(r, CornerRadius::same(7), motion::fade(pal.hover, hv));
    }
    ui.painter().text(
        Pos2::new(r.min.x + 8.0, r.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        FontId::proportional(12.5),
        pal.text,
    );
    // Track + knob, both interpolated by our own motion value.
    let tr = Rect::from_min_size(Pos2::new(r.max.x - 44.0, r.center().y - 9.0), Vec2::new(36.0, 18.0));
    let a = motion::value(ui.ctx(), resp.id.with("sw"), if on { 1.0 } else { 0.0 }, motion::PRESS);
    p.rect_filled(
        tr,
        CornerRadius::same(9),
        motion::mix(pal.checkbox_bg, pal.accent_hero, a),
    );
    p.rect_stroke(
        tr,
        CornerRadius::same(9),
        Stroke::new(1.0, motion::mix(pal.border, pal.accent_hero, a)),
        egui::StrokeKind::Inside,
    );
    let kx = tr.min.x + 9.0 + (tr.width() - 18.0) * a;
    p.circle_filled(Pos2::new(kx, tr.center().y), 7.0, motion::mix(pal.text_muted, pal.text_on_accent, a));
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.clicked()
}

/// A caption plus a wrapping row of value chips; calls `pick` with the new value.
fn chip_row(
    ui: &mut egui::Ui,
    items: &[(&str, f32)],
    current: Option<f32>,
    pal: &ThemePalette,
    mut pick: impl FnMut(f32),
) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
        for &(label, value) in items {
            let on = current.is_some_and(|c| (c - value).abs() < 0.5);
            if chip(ui, label, on, pal).clicked() {
                pick(value);
            }
        }
    });
}

/// A caption plus a row of string chips (sensitivity / scroll multipliers).
fn choice_row(
    ui: &mut egui::Ui,
    caption: &str,
    items: &[&'static str],
    current: &str,
    pal: &ThemePalette,
    mut pick: impl FnMut(&str),
) {
    ui.label(RichText::new(caption).size(12.0).color(pal.text_muted));
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
        for &id in items {
            let on = id.eq_ignore_ascii_case(current);
            if chip(ui, id, on, pal).clicked() {
                pick(id);
            }
        }
    });
    ui.add_space(2.0);
}

/// One small selectable pill. Colours go through the widget visuals so egui
/// interpolates hover/press itself.
fn chip(ui: &mut egui::Ui, label: &str, on: bool, pal: &ThemePalette) -> egui::Response {
    let text = RichText::new(label).size(11.5).color(if on { pal.text_on_accent } else { pal.text });
    let b = egui::Button::new(text).corner_radius(CornerRadius::same(7));
    ui.scope(|ui| {
        ui.spacing_mut().button_padding = Vec2::new(10.0, 4.0);
        let v = ui.visuals_mut();
        let (fill, stroke) = if on {
            (pal.accent_hero, pal.accent_hero)
        } else {
            (pal.pill_bg, pal.border)
        };
        v.widgets.inactive.weak_bg_fill = fill;
        v.widgets.inactive.bg_stroke = Stroke::new(1.0, stroke);
        v.widgets.hovered.weak_bg_fill = if on { pal.accent_hero } else { pal.pill_hover };
        v.widgets.hovered.bg_stroke = Stroke::new(1.0, pal.border_strong);
        v.widgets.active.weak_bg_fill = if on { pal.accent_hero } else { pal.pill_hover };
        v.widgets.active.bg_stroke = Stroke::new(1.0, pal.border_strong);
        ui.add(b)
    })
    .inner
}

/// Secondary action: quiet until hovered.
fn ghost_button(ui: &mut egui::Ui, label: &str, pal: &ThemePalette) -> bool {
    let b = egui::Button::new(RichText::new(label).size(12.5).color(pal.text_muted))
        .corner_radius(CornerRadius::same(8));
    ui.scope(|ui| {
        ui.spacing_mut().button_padding = Vec2::new(12.0, 6.0);
        let v = ui.visuals_mut();
        v.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
        v.widgets.inactive.bg_stroke = Stroke::new(1.0, pal.border);
        v.widgets.hovered.weak_bg_fill = pal.pill_hover;
        v.widgets.hovered.bg_stroke = Stroke::new(1.0, pal.border_strong);
        v.widgets.active.weak_bg_fill = pal.pill_hover;
        v.widgets.active.bg_stroke = Stroke::new(1.0, pal.border_strong);
        ui.add(b).clicked()
    })
    .inner
}

/// The one hero action on the window: blue with black text.
fn hero_button(ui: &mut egui::Ui, label: &str, width: f32, pal: &ThemePalette) -> bool {
    let b = egui::Button::new(RichText::new(label).size(13.0).strong().color(pal.text_on_accent))
        .fill(pal.accent_hero)
        .corner_radius(CornerRadius::same(8))
        .min_size(Vec2::new(width, 32.0));
    ui.add(b).clicked()
}

// ------------------------------------------------------------- animated previews
//
// Both previews are pure painter arithmetic driven by one elapsed-seconds value.
// No textures, no cached meshes, no growing buffers.

/// A miniature Studio: title bar, sliding ribbon tab, Explorer, a rotating part
/// in the viewport, Properties and a status bar. `zoom` scales the chrome so the
/// DPI step shows what a bigger interface actually costs in screen space.
fn paint_mini_studio(p: &egui::Painter, r: Rect, pal: &ThemePalette, time: f32, zoom: f32) {
    if r.width() < 40.0 || r.height() < 30.0 {
        return;
    }
    let z = zoom.clamp(0.5, 2.0);
    let win = r;
    p.rect_filled(win, CornerRadius::same(8), pal.canvas);
    p.rect_stroke(win, CornerRadius::same(8), Stroke::new(1.0, pal.border), egui::StrokeKind::Inside);

    let bar_h = (16.0 * z).min(win.height() * 0.3);
    let bar = Rect::from_min_size(win.min, Vec2::new(win.width(), bar_h));
    p.rect_filled(bar, CornerRadius::same(8), pal.bar);
    // Square off the bottom of the title bar.
    p.rect_filled(
        Rect::from_min_max(Pos2::new(bar.min.x, bar.max.y - 8.0), bar.max),
        0.0,
        pal.bar,
    );
    for (i, col) in [pal.danger, pal.warning, pal.success].iter().enumerate() {
        p.circle_filled(
            Pos2::new(bar.min.x + (10.0 + i as f32 * 9.0) * z, bar.center().y),
            2.6 * z,
            *col,
        );
    }
    if bar.width() > 120.0 * z {
        p.text(
            bar.center(),
            egui::Align2::CENTER_CENTER,
            "RForge",
            FontId::proportional(7.5 * z),
            pal.text_muted,
        );
    }

    let ribbon_h = (15.0 * z).min((win.height() - bar_h) * 0.25);
    let ribbon = Rect::from_min_size(Pos2::new(win.min.x, bar.max.y), Vec2::new(win.width(), ribbon_h));
    p.rect_filled(ribbon, 0.0, pal.chrome);
    // Four tabs; the active pill drifts between them on a slow loop.
    let tab_w = (ribbon.width() / 4.6).max(14.0);
    let drift = if motion::enabled() { (time * 0.35).sin() * 0.5 + 0.5 } else { 0.0 };
    let idx = (drift * 3.0).round();
    let pill_x = ribbon.min.x + 4.0 + idx * tab_w;
    let pill = Rect::from_min_size(
        Pos2::new(pill_x, ribbon.min.y + 2.0),
        Vec2::new(tab_w - 3.0, (ribbon_h - 4.0).max(4.0)),
    );
    p.rect_filled(pill, CornerRadius::same(4), pal.tab_active);
    for i in 0..4 {
        let cx = ribbon.min.x + 4.0 + i as f32 * tab_w + (tab_w - 3.0) * 0.5;
        if cx > ribbon.max.x - 6.0 {
            break;
        }
        p.rect_filled(
            Rect::from_center_size(Pos2::new(cx, ribbon.center().y), Vec2::new(tab_w * 0.5, 2.0 * z)),
            CornerRadius::same(1),
            if (i as f32 - idx).abs() < 0.5 { pal.text } else { pal.text_dim },
        );
    }

    let body = Rect::from_min_max(
        Pos2::new(win.min.x, ribbon.max.y),
        Pos2::new(win.max.x, win.max.y - (10.0 * z).min(win.height() * 0.12)),
    );
    let side_w = (54.0 * z).min(body.width() * 0.32);
    let props_w = (48.0 * z).min(body.width() * 0.28);
    let explorer = Rect::from_min_size(body.min, Vec2::new(side_w, body.height()));
    let props = Rect::from_min_max(Pos2::new(body.max.x - props_w, body.min.y), body.max);
    let view = Rect::from_min_max(
        Pos2::new(explorer.max.x, body.min.y),
        Pos2::new(props.min.x, body.max.y),
    );

    // Explorer: alternating rows with a tiny icon block, one row selected.
    p.rect_filled(explorer, 0.0, pal.panel);
    let row_h = (9.0 * z).max(4.0);
    let rows = ((explorer.height() - 4.0) / row_h) as usize;
    let sel = if motion::enabled() { ((time * 0.5) as usize) % rows.max(1) } else { 0 };
    for i in 0..rows.min(24) {
        let rr = Rect::from_min_size(
            Pos2::new(explorer.min.x + 2.0, explorer.min.y + 3.0 + i as f32 * row_h),
            Vec2::new(explorer.width() - 4.0, row_h - 1.5),
        );
        if rr.max.y > explorer.max.y - 1.0 {
            break;
        }
        if i == sel {
            p.rect_filled(rr, CornerRadius::same(2), pal.explorer_selected);
        } else if i % 2 == 1 {
            p.rect_filled(rr, CornerRadius::same(2), pal.explorer_row_alt);
        }
        let indent = if i % 3 == 0 { 0.0 } else { 4.0 * z };
        p.rect_filled(
            Rect::from_min_size(Pos2::new(rr.min.x + 3.0 + indent, rr.center().y - 1.5 * z), Vec2::splat(3.0 * z)),
            CornerRadius::same(1),
            if i == sel { pal.accent_hero } else { pal.text_dim },
        );
        p.rect_filled(
            Rect::from_min_size(
                Pos2::new(rr.min.x + 9.0 + indent, rr.center().y - 0.9 * z),
                Vec2::new((rr.width() - 14.0 - indent).max(2.0), 1.8 * z),
            ),
            CornerRadius::same(1),
            if i == sel { pal.text } else { pal.text_muted },
        );
    }

    // Properties: caption/value pairs.
    p.rect_filled(props, 0.0, pal.panel);
    p.vline(props.min.x, props.y_range(), Stroke::new(1.0, pal.divider));
    let prow_h = (11.0 * z).max(5.0);
    let prows = ((props.height() - 4.0) / prow_h) as usize;
    for i in 0..prows.min(20) {
        let y = props.min.y + 4.0 + i as f32 * prow_h;
        if y + prow_h > props.max.y - 1.0 {
            break;
        }
        p.rect_filled(
            Rect::from_min_size(Pos2::new(props.min.x + 4.0, y), Vec2::new(props.width() * 0.34, 1.6 * z)),
            CornerRadius::same(1),
            pal.text_dim,
        );
        p.rect_filled(
            Rect::from_min_size(
                Pos2::new(props.min.x + 4.0, y + 3.4 * z),
                Vec2::new(props.width() - 8.0, 3.0 * z),
            ),
            CornerRadius::same(1),
            pal.input_bg,
        );
    }

    // Viewport: floor grid, a rotating part and a selection box.
    p.rect_filled(view, 0.0, pal.script_bg);
    p.vline(view.min.x, view.y_range(), Stroke::new(1.0, pal.divider));
    let vc = view.center();
    let s = view.width().min(view.height()) * 0.20;
    if s > 3.0 {
        // Floor: converging lines, cheap perspective.
        let horizon = view.min.y + view.height() * 0.42;
        for i in 1..=5 {
            let f = i as f32 / 5.0;
            let y = horizon + (view.max.y - horizon) * f * f;
            p.hline(view.x_range(), y, Stroke::new(0.6, motion::fade(pal.divider, 0.55)));
        }
        for i in -2..=2 {
            let x0 = vc.x + i as f32 * s * 0.7;
            let x1 = vc.x + i as f32 * s * 2.4;
            p.line_segment(
                [Pos2::new(x0, horizon), Pos2::new(x1, view.max.y)],
                Stroke::new(0.6, motion::fade(pal.divider, 0.45)),
            );
        }

        let ang = if motion::enabled() { time * 0.55 } else { 0.7 };
        let (sa, ca) = ang.sin_cos();
        let tilt = 0.52_f32;
        let (st, ct) = tilt.sin_cos();
        let verts = [
            [-1.0, -1.0, -1.0], [1.0, -1.0, -1.0], [1.0, 1.0, -1.0], [-1.0, 1.0, -1.0],
            [-1.0, -1.0, 1.0], [1.0, -1.0, 1.0], [1.0, 1.0, 1.0], [-1.0, 1.0, 1.0],
        ];
        let mut proj = [Pos2::ZERO; 8];
        let mut depth = [0.0_f32; 8];
        for (i, v) in verts.iter().enumerate() {
            let x1 = v[0] * ca + v[2] * sa;
            let z1 = -v[0] * sa + v[2] * ca;
            let y2 = v[1] * ct - z1 * st;
            let z2 = v[1] * st + z1 * ct;
            let k = 3.4 / (3.4 + z2);
            proj[i] = Pos2::new(vc.x + x1 * k * s, vc.y + y2 * k * s);
            depth[i] = z2;
        }
        const FACES: [[usize; 4]; 6] = [
            [0, 1, 2, 3], [4, 5, 6, 7], [0, 1, 5, 4],
            [2, 3, 7, 6], [1, 2, 6, 5], [0, 3, 7, 4],
        ];
        let mut order = [(0.0_f32, 0_usize); 6];
        for (i, f) in FACES.iter().enumerate() {
            order[i] = ((depth[f[0]] + depth[f[1]] + depth[f[2]] + depth[f[3]]) * 0.25, i);
        }
        order.sort_unstable_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
        for &(_, fi) in &order {
            let f = FACES[fi];
            let shade = 0.55 + 0.45 * (1.0 - (order.iter().position(|o| o.1 == fi).unwrap_or(0) as f32 / 5.0));
            let fill = motion::mix(pal.accent_hero, pal.accent_secondary, 1.0 - shade);
            p.add(egui::Shape::convex_polygon(
                vec![proj[f[0]], proj[f[1]], proj[f[2]], proj[f[3]]],
                motion::fade(fill, 0.92),
                Stroke::new(0.8, motion::fade(pal.text, 0.35)),
            ));
        }
        // Selection box with corner handles, like Studio's.
        let bb = Rect::from_points(&proj).expand(s * 0.22);
        p.rect_stroke(bb, 0.0, Stroke::new(0.8, motion::fade(pal.accent_hero, 0.8)), egui::StrokeKind::Outside);
        for c in [bb.min, Pos2::new(bb.max.x, bb.min.y), Pos2::new(bb.min.x, bb.max.y), bb.max] {
            p.rect_filled(Rect::from_center_size(c, Vec2::splat(3.0)), 0.0, pal.accent_hero);
        }
    }

    // Status bar with a slow shimmer.
    let sb = Rect::from_min_max(Pos2::new(win.min.x, body.max.y), win.max);
    p.rect_filled(sb, 0.0, pal.status_bar);
    let ph = if motion::enabled() { (time * 0.4).fract() } else { 0.3 };
    let sweep = Rect::from_min_size(
        Pos2::new(sb.min.x + sb.width() * ph, sb.min.y + 2.0),
        Vec2::new((sb.width() * 0.18).max(6.0), (sb.height() - 4.0).max(1.0)),
    );
    let sweep = sweep.intersect(sb);
    if sweep.is_positive() {
        p.rect_filled(sweep, CornerRadius::same(2), motion::fade(pal.accent_hero, 0.5));
    }
}

/// The pointer step: a touchpad on one side, a screen on the other. A finger
/// traces a figure-eight, the cursor answers at the chosen sensitivity, taps
/// ripple, and a two-finger phase scrolls the screen's rows.
fn paint_pointer_demo(p: &egui::Painter, r: Rect, pal: &ThemePalette, time: f32) {
    if r.width() < 40.0 || r.height() < 30.0 {
        return;
    }
    let on = rs::virtual_mouse_enabled();
    let sens = rs::virtual_mouse_sensitivity().clamp(0.25, 3.0);
    let scroll = rs::virtual_mouse_scroll_speed().clamp(0.25, 3.0);
    let natural = rs::virtual_mouse_natural_scroll();
    let tap_click = rs::virtual_mouse_tap_click();
    let opacity = rs::virtual_mouse_opacity();
    let anim = motion::enabled();
    let time = if anim { time } else { 1.2 };

    let side_by_side = r.width() > r.height() * 1.25;
    let (pad, scr) = if side_by_side {
        let pw = r.width() * 0.44;
        (
            Rect::from_min_size(r.min, Vec2::new(pw - 8.0, r.height())),
            Rect::from_min_max(Pos2::new(r.min.x + pw + 4.0, r.min.y), r.max),
        )
    } else {
        let ph = r.height() * 0.46;
        (
            Rect::from_min_size(r.min, Vec2::new(r.width(), ph - 6.0)),
            Rect::from_min_max(Pos2::new(r.min.x, r.min.y + ph + 2.0), r.max),
        )
    };

    // ---- touchpad ----
    p.rect_filled(pad, CornerRadius::same(9), pal.input_bg);
    p.rect_stroke(pad, CornerRadius::same(9), Stroke::new(1.0, pal.border), egui::StrokeKind::Inside);
    // Dot grid so the surface reads as a touch area.
    let step = 12.0;
    let nx = (pad.width() / step) as i32;
    let ny = (pad.height() / step) as i32;
    for iy in 1..ny {
        for ix in 1..nx {
            let q = Pos2::new(pad.min.x + ix as f32 * step, pad.min.y + iy as f32 * step);
            if pad.contains(q) {
                p.circle_filled(q, 0.7, motion::fade(pal.text_dim, 0.5));
            }
        }
    }
    p.text(
        Pos2::new(pad.center().x, pad.max.y - 8.0),
        egui::Align2::CENTER_CENTER,
        t("Touchpad"),
        FontId::proportional(8.5),
        pal.text_dim,
    );

    // ---- screen ----
    p.rect_filled(scr, CornerRadius::same(9), pal.canvas);
    p.rect_stroke(scr, CornerRadius::same(9), Stroke::new(1.0, pal.border), egui::StrokeKind::Inside);
    let head = Rect::from_min_size(scr.min, Vec2::new(scr.width(), (scr.height() * 0.16).max(8.0)));
    p.rect_filled(head, CornerRadius::same(9), pal.bar);
    p.rect_filled(Rect::from_min_max(Pos2::new(head.min.x, head.max.y - 6.0), head.max), 0.0, pal.bar);

    // A 6 s cycle: move, then a two-finger scroll, then a tap.
    let cycle = (time % 6.0) / 6.0;
    let scrolling = cycle > 0.5 && cycle < 0.78;
    let tapping = cycle >= 0.82;

    // Screen rows, shifted while scrolling.
    let row_h = (scr.height() * 0.13).max(5.0);
    let shift = if scrolling {
        let f = (cycle - 0.5) / 0.28;
        let dir = if natural { -1.0 } else { 1.0 };
        f * row_h * 2.4 * scroll * dir
    } else {
        0.0
    };
    let inner = scr.shrink2(Vec2::new(6.0, 4.0));
    let rows_top = head.max.y.min(inner.max.y);
    let clip = p.with_clip_rect(Rect::from_min_max(Pos2::new(inner.min.x, rows_top), inner.max));
    for i in 0..8 {
        let y = rows_top + 4.0 + i as f32 * row_h + shift;
        let rr = Rect::from_min_size(Pos2::new(inner.min.x, y), Vec2::new(inner.width(), (row_h - 2.0).max(1.0)));
        if rr.max.y < rows_top || rr.min.y > inner.max.y {
            continue;
        }
        clip.rect_filled(rr, CornerRadius::same(2), if i % 2 == 0 { pal.panel } else { pal.panel_alt });
        clip.rect_filled(
            Rect::from_min_size(Pos2::new(rr.min.x + 3.0, rr.center().y - 0.8), Vec2::new(rr.width() * 0.55, 1.6)),
            CornerRadius::same(1),
            pal.text_dim,
        );
    }

    // ---- finger path ----
    let pc = pad.center();
    let px = pad.width() * 0.30;
    let py = pad.height() * 0.26;
    let path = |tt: f32| -> Pos2 {
        Pos2::new(pc.x + (tt * 0.9).sin() * px, pc.y + (tt * 1.8).sin() * py)
    };
    if !on {
        // Pointer disabled: show the surface idle and say so on the screen.
        p.text(
            scr.center(),
            egui::Align2::CENTER_CENTER,
            t("Pointer off"),
            FontId::proportional(9.5),
            pal.text_dim,
        );
        return;
    }

    if scrolling {
        // Two fingers sliding together.
        let f = (cycle - 0.5) / 0.28;
        let dir = if natural { 1.0 } else { -1.0 };
        for k in 0..2 {
            let q = Pos2::new(
                pc.x + (k as f32 - 0.5) * 16.0,
                pc.y + (f - 0.5) * pad.height() * 0.42 * dir,
            );
            p.circle_filled(q, 6.0, motion::fade(pal.accent_hero, 0.30));
            p.circle_filled(q, 3.4, motion::fade(pal.accent_hero, 0.85));
        }
        // Direction arrows on the screen.
        let ax = scr.max.x - 10.0;
        let ay = scr.center().y;
        let d = if natural { -1.0 } else { 1.0 };
        for k in 0..2 {
            let y = ay + (k as f32 - 0.5) * 12.0;
            p.add(egui::Shape::convex_polygon(
                vec![
                    Pos2::new(ax - 3.0, y - 2.0 * d),
                    Pos2::new(ax + 3.0, y - 2.0 * d),
                    Pos2::new(ax, y + 3.0 * d),
                ],
                motion::fade(pal.accent_hero, 0.8),
                Stroke::NONE,
            ));
        }
    } else {
        // Motion trail, computed analytically so nothing is stored.
        for k in (1..=6).rev() {
            let q = path(time - k as f32 * 0.05);
            p.circle_filled(q, 2.2, motion::fade(pal.accent_hero, 0.10 * (7 - k) as f32));
        }
        let f = path(time);
        p.circle_filled(f, 8.0, motion::fade(pal.accent_hero, 0.22));
        p.circle_filled(f, 4.2, motion::fade(pal.accent_hero, 0.9));

        // Cursor answers at the chosen sensitivity, clamped to the screen.
        let sc = scr.center();
        let nx = (f.x - pc.x) / px.max(1.0);
        let ny = (f.y - pc.y) / py.max(1.0);
        let half = Vec2::new(scr.width() * 0.34, scr.height() * 0.30);
        let cur = Pos2::new(
            (sc.x + nx * sens * half.x).clamp(scr.min.x + 6.0, scr.max.x - 8.0),
            (sc.y + ny * sens * half.y).clamp(head.max.y + 4.0, scr.max.y - 8.0),
        );
        // Tap ripple.
        if tapping && tap_click {
            let f2 = ((cycle - 0.82) / 0.18).clamp(0.0, 1.0);
            p.circle_stroke(
                cur,
                4.0 + 14.0 * f2,
                Stroke::new(1.4, motion::fade(pal.accent_hero, 1.0 - f2)),
            );
        }
        let a = opacity.clamp(0.15, 1.0);
        // Arrow cursor with a dark outline so it reads on any theme.
        let pts = vec![
            cur,
            Pos2::new(cur.x + 1.0, cur.y + 13.0),
            Pos2::new(cur.x + 4.6, cur.y + 9.6),
            Pos2::new(cur.x + 9.4, cur.y + 9.0),
        ];
        p.add(egui::Shape::convex_polygon(
            pts,
            motion::fade(pal.text, a),
            Stroke::new(0.9, motion::fade(pal.canvas, a)),
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hidden_wizard_never_shows() {
        let w = Welcome::hidden();
        assert!(!w.is_active());
    }

    #[test]
    fn navigation_stays_inside_the_three_steps() {
        let mut w = Welcome::hidden();
        w.go(2);
        assert_eq!(w.page, 2);
        assert!(w.dir > 0.0);
        // Past the end clamps to the last step instead of overflowing.
        w.go(9);
        assert_eq!(w.page, STEPS - 1);
        w.go(0);
        assert_eq!(w.page, 0);
        assert!(w.dir < 0.0);
    }

    #[test]
    fn scale_draft_round_trips_through_the_setting() {
        if std::env::var_os("RUSTUDIO_UI_SCALE").is_some() {
            return;
        }
        let mut w = Welcome::hidden();
        w.scale_auto = false;
        w.scale_pct = 125.0;
        w.commit_scale();
        assert_eq!(rs::ui_scale(), Some(1.25));

        w.scale_auto = true;
        w.commit_scale();
        assert_eq!(rs::ui_scale(), None);
    }

    #[test]
    fn every_step_offers_a_theme_and_the_default_is_creator() {
        let c = theme_choices();
        assert!(c.len() >= 4);
        assert_eq!(c.iter().filter(|x| x.default).count(), 1);
        assert_eq!(c[0].id, "creator");
    }
}
