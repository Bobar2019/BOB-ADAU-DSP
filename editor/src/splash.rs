//! Startup splash: a dark modal tutorial walking through wiring the ICP3 USBi and the APM2 board.
//!
//! Shown at startup unless disabled (`ui.show_splash=0` in `ui.txt`), and reopenable any time from
//! Help ▸ Tutoriel de connexion (which also re-enables the startup display). Six illustrated steps
//! with a crossfade between images and an optional auto-play slideshow; the step PNGs are decoded
//! with eframe's PNG decoder (already in `Cargo.lock`) and a painted fallback covers a missing or
//! undecodable image.

#![cfg_attr(target_arch = "wasm32", allow(dead_code))]

use super::*;
#[cfg(not(target_arch = "wasm32"))]
use eframe::egui::TextureOptions;
use eframe::egui::{
    Align, Align2, CursorIcon, FontId, Frame, Id, Layout, Margin, RichText, StrokeKind, TextureHandle,
};

/// Number of tutorial steps.
const STEP_COUNT: usize = 6;
/// Seconds the crossfade between two step images lasts.
const FADE_SECS: f32 = 0.30;
/// Seconds the slideshow waits on each step while auto-play is on.
const AUTO_SECS: f64 = 4.0;

/// Splash palette: always dark, whatever the app's light/dark theme.
const BG: Color32 = Color32::from_rgb(17, 20, 26);
const CARD: Color32 = Color32::from_rgb(24, 28, 36);
const CARD_HI: Color32 = Color32::from_rgb(33, 39, 50);
const BORDER: Color32 = Color32::from_rgb(52, 60, 74);
const TEXT: Color32 = Color32::from_rgb(236, 240, 246);
const MUTED: Color32 = Color32::from_rgb(150, 160, 174);
const GREEN: Color32 = Color32::from_rgb(67, 176, 100);
const GREEN_DARK: Color32 = Color32::from_rgb(10, 24, 14);
const ORANGE: Color32 = Color32::from_rgb(240, 150, 40);
/// Bright orange the moving segment and the last-step arc light up to.
const ORANGE_LIT: Color32 = Color32::from_rgb(255, 176, 64);
const GREY: Color32 = Color32::from_rgb(78, 86, 100);
/// Quiet slate of upcoming timeline circles, and the dark track behind the line.
const SLATE: Color32 = Color32::from_rgb(46, 54, 68);
const TRACK: Color32 = Color32::from_rgb(44, 52, 66);
/// Timeline green (`#1DB954`) for completed steps and the filled part of the line.
const TRACK_GREEN: Color32 = Color32::from_rgb(0x1D, 0xB9, 0x54);

struct Step {
    /// Step title (also the fallback heading and the progress segment's tooltip).
    title: &'static str,
    /// One-line explanation shown under the image.
    caption: &'static str,
}

const STEPS: [Step; STEP_COUNT] = [
    Step {
        title: "Tout débrancher",
        caption: "Débranchez l'ICP3, l'APM2 et leurs câbles USB avant de commencer.",
    },
    Step {
        title: "Brancher l'ICP3 au port USB du Mac",
        caption: "Reliez l'ICP3 au Mac avec un câble USB de données.",
    },
    Step {
        title: "Appuyer sur Reset (KEY1) sur l'ICP3",
        caption: "Un appui bref sur KEY1 remet l'ICP3 dans un état propre.",
    },
    Step {
        title: "Alimenter l'APM2 en USB + appuyer sur Reset (SW2)",
        caption: "Branchez l'APM2 en USB, puis appuyez sur SW2 pour le réinitialiser.",
    },
    Step {
        title: "Brancher la nappe 6 contacts de l'ICP3 sur l'APM2",
        caption: "Reliez la nappe 6 contacts entre l'ICP3 et l'APM2, connecteurs bien alignés.",
    },
    Step {
        title: "Tester la connexion avec Download",
        caption: "Une fois le Download OK, l'écriture EEPROM passe sans souci.",
    },
];

/// Step illustrations (`editor/assets/splash/step_1.png` … `step_6.png`), embedded at build time.
const STEP_IMAGES: [&[u8]; STEP_COUNT] = [
    include_bytes!("../assets/splash/step_1.png"),
    include_bytes!("../assets/splash/step_2.png"),
    include_bytes!("../assets/splash/step_3.png"),
    include_bytes!("../assets/splash/step_4.png"),
    include_bytes!("../assets/splash/step_5.png"),
    include_bytes!("../assets/splash/step_6.png"),
];

/// State of the modal splash: open or not, current step, lazily decoded textures, crossfade and
/// auto-play timing.
pub(crate) struct Splash {
    open: bool,
    step: usize,
    /// Whether the splash opens at startup (`ui.show_splash` in `ui.txt`).
    show_at_startup: bool,
    auto_play: bool,
    textures: [Option<TextureHandle>; STEP_COUNT],
    /// Whether each embedded image's PNG decode was already attempted (a missing/invalid one fails
    /// once, then the painted fallback stands in for it).
    attempted: [bool; STEP_COUNT],
    /// Previously shown step, painted under the current one while the crossfade runs.
    prev: Option<usize>,
    fade_start: f64,
    /// `input().time` when the current step was shown (drives auto-play; `None` until first painted).
    shown_at: Option<f64>,
    /// Auto-play progress through the current step (0..=1), frozen while paused.
    progress: f32,
}

impl Splash {
    pub(crate) fn new(show_at_startup: bool) -> Self {
        Self {
            open: show_at_startup,
            step: 0,
            show_at_startup,
            auto_play: true,
            textures: std::array::from_fn(|_| None),
            attempted: [false; STEP_COUNT],
            prev: None,
            fade_start: 0.0,
            shown_at: None,
            progress: 0.0,
        }
    }

    /// Reopen the tutorial from the menu: back on the first step, playing again, and re-enabling the
    /// startup display.
    pub(crate) fn reopen(&mut self) {
        self.open = true;
        self.show_at_startup = true;
        self.step = 0;
        self.auto_play = true;
        self.prev = None;
        self.shown_at = None;
        self.progress = 0.0;
    }

    /// Jump to `step` (clamped) and restart the step chrono: the old step stays painted under the
    /// new one until the crossfade ends.
    fn goto(&mut self, step: usize, now: f64) {
        let step = step.min(STEP_COUNT - 1);
        if step != self.step {
            self.prev = Some(self.step);
            self.fade_start = now;
            self.step = step;
        }
        self.shown_at = Some(now);
        self.progress = 0.0;
    }

    /// The decoded texture for step `i`, loaded lazily on first use; `None` when the image is
    /// missing or can't be decoded (the painted fallback then shows instead).
    fn texture(&mut self, ctx: &egui::Context, i: usize) -> Option<TextureHandle> {
        #[cfg(target_arch = "wasm32")]
        {
            // The PNG decoder (`eframe::icon_data`) is desktop-only: the painted fallback shows.
            let _ = (ctx, i);
            None
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            if !self.attempted[i] {
                self.attempted[i] = true;
                if let Ok(icon) = eframe::icon_data::from_png_bytes(STEP_IMAGES[i]) {
                    let size = [icon.width as usize, icon.height as usize];
                    let image = egui::ColorImage::from_rgba_unmultiplied(size, &icon.rgba);
                    let name = format!("splash_step_{}", i + 1);
                    self.textures[i] = Some(ctx.load_texture(name, image, TextureOptions::LINEAR));
                }
            }
            self.textures[i].clone()
        }
    }

    /// Draw the modal if open; returns a status-bar message when saving a preference failed.
    pub(crate) fn show(&mut self, ctx: &egui::Context) -> Option<String> {
        if !self.open {
            return None;
        }
        let now = ctx.input(|i| i.time);
        if self.shown_at.is_none() {
            self.shown_at = Some(now);
        }
        if self.auto_play {
            let p = (now - self.shown_at.unwrap_or(now)).max(0.0) / AUTO_SECS;
            if p >= 1.0 {
                let next = (self.step + 1) % STEP_COUNT;
                self.goto(next, now);
            } else {
                self.progress = p as f32;
            }
        }
        let step = self.step;
        let prev = self.prev;
        let progress = self.progress.clamp(0.0, 1.0);
        let show_at_startup = self.show_at_startup;
        let auto_play = self.auto_play;
        let fade = if prev.is_some() {
            ((now - self.fade_start) / f64::from(FADE_SECS)).clamp(0.0, 1.0) as f32
        } else {
            1.0
        };
        // Decode/upload before the closure so it only reads local copies.
        let cur_tex = self.texture(ctx, step);
        let prev_tex = prev.and_then(|i| self.texture(ctx, i));

        let mut jump_to: Option<usize> = None;
        let mut close = false;
        let mut toggle_auto = false;
        let mut hide_changed: Option<bool> = None;

        let screen = ctx.content_rect();
        let frame = Frame::new()
            .fill(BG)
            .stroke(Stroke::new(1.0, BORDER))
            .corner_radius(egui::CornerRadius::same(12))
            .inner_margin(Margin::same(18));
        let _ = egui::Modal::new(Id::unique("startup_splash"))
            .frame(frame)
            .backdrop_color(Color32::from_black_alpha(215))
            .show(ctx, |ui| {
                // The splash is always dark, even when the app runs the light theme.
                let vis = ui.visuals_mut();
                *vis = egui::Visuals::dark();
                vis.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT);
                vis.widgets.hovered.fg_stroke = Stroke::new(1.0, Color32::WHITE);
                vis.widgets.active.fg_stroke = Stroke::new(1.0, Color32::WHITE);
                vis.widgets.noninteractive.fg_stroke = Stroke::new(1.0, MUTED);
                vis.widgets.inactive.weak_bg_fill = CARD_HI;
                vis.widgets.hovered.weak_bg_fill = BORDER;
                vis.widgets.active.weak_bg_fill = GREY;
                vis.widgets.inactive.bg_stroke = Stroke::new(1.0, BORDER);
                vis.widgets.hovered.bg_stroke = Stroke::new(1.0, GREY);
                ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
                ui.spacing_mut().button_padding = Vec2::new(10.0, 5.0);
                ui.spacing_mut().interact_size.y = 26.0;

                let content_w = (screen.width() - 96.0).clamp(320.0, 640.0);
                ui.set_width(content_w);

                // ---- header: title + subtitle on the left, version badge and close on the right ----
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new("BOB-ADAU-DSP").size(22.0).strong().color(TEXT));
                        ui.label(RichText::new("Connexion ICP3 & APM2").size(13.0).color(MUTED));
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let x = ui
                            .add(egui::Button::new(RichText::new("×").size(18.0).color(MUTED)).frame(false));
                        if x.on_hover_text("Fermer").clicked() {
                            close = true;
                        }
                        Frame::new()
                            .fill(CARD)
                            .stroke(Stroke::new(1.0, BORDER))
                            .corner_radius(egui::CornerRadius::same(9))
                            .inner_margin(Margin::symmetric(8, 2))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(format!("v{}", env!("CARGO_PKG_VERSION")))
                                        .size(11.0)
                                        .color(MUTED),
                                );
                            });
                    });
                });

                // ---- central illustration: crossfade between steps, painted fallback underneath ----
                ui.add_space(8.0);
                let aspect = 16.0 / 9.0;
                let max_h = (screen.height() - 300.0).clamp(150.0, content_w / aspect);
                let card_w = (max_h * aspect).min(content_w);
                let card_h = card_w / aspect;
                let (outer, _) = ui.allocate_exact_size(Vec2::new(content_w, card_h), Sense::hover());
                let card = Rect::from_center_size(outer.center(), Vec2::new(card_w, card_h));
                let p = ui.painter_at(outer);
                p.rect_filled(card, 8.0, CARD);
                paint_fallback(&p, card, step);
                let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
                if fade < 1.0 {
                    if let Some(tex) = &prev_tex {
                        p.image(tex.id(), card, uv, Color32::WHITE);
                    }
                    if let Some(tex) = &cur_tex {
                        let a = (fade * 255.0).round() as u8;
                        p.image(tex.id(), card, uv, Color32::from_white_alpha(a));
                    }
                } else if let Some(tex) = &cur_tex {
                    p.image(tex.id(), card, uv, Color32::WHITE);
                }
                p.rect_stroke(card, 8.0, Stroke::new(1.0, BORDER), StrokeKind::Inside);

                // ---- current step title + caption, with the auto-play toggle on the right ----
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(STEPS[step].title).size(16.0).strong().color(TEXT));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let (label, tip) = if auto_play {
                            ("Pause", "Mettre la lecture automatique en pause")
                        } else {
                            ("Lecture auto", "Relancer la lecture automatique")
                        };
                        if ui
                            .add(
                                egui::Button::new(RichText::new(label).size(11.0).color(MUTED))
                                    .corner_radius(6),
                            )
                            .on_hover_text(tip)
                            .clicked()
                        {
                            toggle_auto = true;
                        }
                    });
                });
                ui.label(
                    RichText::new(format!("Étape {} sur {} — {}", step + 1, STEP_COUNT, STEPS[step].caption))
                        .size(12.0)
                        .color(MUTED),
                );

                // ---- animated timeline: six clickable circles joined by a progress line ----
                ui.add_space(14.0);
                if let Some(i) = paint_timeline(ui, content_w, step, progress) {
                    jump_to = Some(i);
                }
                ui.add_space(10.0);

                // ---- footer: "don't show again" on the left, navigation buttons on the right ----
                ui.add_space(8.0);
                ui.separator();
                ui.add_space(2.0);
                ui.horizontal(|ui| {
                    let mut hide = !show_at_startup;
                    if ui
                        .checkbox(&mut hide, "Ne plus afficher au démarrage")
                        .on_hover_text(
                            "Mémorisé dans les préférences. Réactivable via Aide ▸ Tutoriel de \
                             connexion.",
                        )
                        .changed()
                    {
                        hide_changed = Some(hide);
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let start = ui.add(
                            egui::Button::new(RichText::new("Commencer").strong().color(GREEN_DARK))
                                .fill(GREEN)
                                .corner_radius(6)
                                .min_size(Vec2::new(104.0, 28.0)),
                        );
                        if start.on_hover_text("Fermer le tutoriel et commencer").clicked() {
                            close = true;
                        }
                        let next = ui.add_enabled(
                            step + 1 < STEP_COUNT,
                            egui::Button::new("Suivant").corner_radius(6).min_size(Vec2::new(88.0, 28.0)),
                        );
                        if next.clicked() {
                            jump_to = Some(step + 1);
                        }
                        let back = ui.add_enabled(
                            step > 0,
                            egui::Button::new("Précédent").corner_radius(6).min_size(Vec2::new(96.0, 28.0)),
                        );
                        if back.clicked() {
                            jump_to = Some(step - 1);
                        }
                    });
                });
            });

        let mut msg = None;
        if let Some(hide) = hide_changed {
            self.show_at_startup = !hide;
            if let Err(e) = settings::save_show_splash(self.show_at_startup) {
                msg = Some(format!("Couldn't save splash preference: {e}"));
            }
        }
        if let Some(i) = jump_to {
            self.goto(i, now); // clicking a circle also restarts the chrono
        }
        if toggle_auto {
            self.auto_play = !self.auto_play;
            if self.auto_play {
                // Resume from where the pause froze the timeline.
                self.shown_at = Some(now - f64::from(self.progress) * AUTO_SECS);
            }
        }
        if close {
            self.open = false;
            return msg;
        }
        if self.prev.is_some() {
            let t = ((now - self.fade_start) / f64::from(FADE_SECS)).clamp(0.0, 1.0);
            if t < 1.0 {
                ctx.request_repaint(); // animate the crossfade
            } else {
                self.prev = None;
            }
        }
        if self.auto_play {
            ctx.request_repaint(); // animate the advancing line (and the last-step arc)
        }
        msg
    }
}

impl App {
    /// Reopen the connection tutorial from the menu and re-enable showing it at startup.
    pub(crate) fn open_splash_tutorial(&mut self) {
        self.splash.reopen();
        if let Err(e) = settings::save_show_splash(true) {
            self.set_status(format!("Couldn't save splash preference: {e}"));
        }
    }

    /// Draw the startup splash modal while it is open.
    pub(crate) fn splash_window(&mut self, ctx: &egui::Context) {
        if let Some(msg) = self.splash.show(ctx) {
            self.set_status(msg);
        }
    }
}

/// Painted 6-step timeline: circles evenly spaced on a horizontal line, all clickable. The line is
/// filled green behind the active step, and an animated green→orange gradient segment (or, on the
/// last step, a sweeping orange arc around the sixth circle) follows the auto-play timer
/// `progress` (0..=1). Returns the step that was clicked, if any.
fn paint_timeline(ui: &mut egui::Ui, width: f32, step: usize, progress: f32) -> Option<usize> {
    const R: f32 = 13.0;
    const LINE_W: f32 = 5.0;
    const PAD: f32 = 24.0;
    const PIECES: usize = 36;
    let (outer, _) = ui.allocate_exact_size(Vec2::new(width, 52.0), Sense::hover());
    let y = outer.center().y;
    let x1 = outer.left() + PAD;
    let x6 = outer.right() - PAD;
    let dx = (x6 - x1) / (STEP_COUNT as f32 - 1.0);
    let centers: [Pos2; STEP_COUNT] = std::array::from_fn(|i| Pos2::new(x1 + i as f32 * dx, y));

    // Interactions first, so hover feedback can be painted with the circles.
    let mut clicked = None;
    let mut hovered = [false; STEP_COUNT];
    for (i, c) in centers.iter().enumerate() {
        let hit = Rect::from_center_size(*c, Vec2::splat(2.0 * R + 10.0));
        let id = ui.make_persistent_id(("splash_timeline_step", i));
        let resp = ui.interact(hit, id, Sense::click());
        hovered[i] = resp.hovered();
        let resp = resp.on_hover_cursor(CursorIcon::PointingHand).on_hover_text(format!(
            "{} — {}",
            i + 1,
            STEPS[i].title
        ));
        if resp.clicked() {
            clicked = Some(i);
        }
    }

    let p = ui.painter_at(outer);
    // Full dark track between the first and last circles, then the solid green part behind the
    // active step.
    p.line_segment([centers[0], centers[STEP_COUNT - 1]], Stroke::new(LINE_W, TRACK));
    if step > 0 {
        p.line_segment([centers[0], centers[step]], Stroke::new(LINE_W, TRACK_GREEN));
    }
    if step + 1 < STEP_COUNT {
        // Segment from the active circle to the next: a green → bright orange gradient whose length
        // follows the timer; it reaches the next circle as the step advances.
        if progress > 0.0 {
            let from = centers[step];
            let span = centers[step + 1] - from;
            let head = from + span * progress;
            p.line_segment([from, head], Stroke::new(LINE_W + 6.0, glow(ORANGE_LIT, 42)));
            for k in 0..PIECES {
                let a = progress * k as f32 / PIECES as f32;
                let b = progress * (k + 1) as f32 / PIECES as f32;
                let t = (k as f32 + 0.5) / PIECES as f32;
                let col = TRACK_GREEN.lerp_to_gamma(ORANGE_LIT, t);
                p.line_segment([from + span * a, from + span * b], Stroke::new(LINE_W, col));
            }
            p.circle_filled(head, 3.5, ORANGE_LIT);
        }
    } else if progress > 0.0 {
        // Last step: an orange arc sweeps around the sixth circle until the slideshow loops.
        let c = centers[STEP_COUNT - 1];
        paint_arc(&p, c, R + 6.0, progress, Stroke::new(8.5, glow(ORANGE_LIT, 44)));
        paint_arc(&p, c, R + 6.5, progress, Stroke::new(3.0, ORANGE_LIT));
    }

    for (i, c) in centers.iter().enumerate() {
        let c = *c;
        if i < step {
            // Done: solid green disc with a crisp dark tick.
            p.circle_filled(c, R, TRACK_GREEN);
            paint_check(&p, c, 12.0, GREEN_DARK);
        } else if i == step {
            // Active: orange disc whose halo, fill and number light up as the line arrives.
            let lit = progress.clamp(0.0, 1.0);
            let halo_a = (30.0 + 60.0 * lit + if hovered[i] { 20.0 } else { 0.0 }) as u8;
            p.circle_filled(c, R + 7.0 + 2.0 * lit, glow(ORANGE_LIT, halo_a));
            let fill = Color32::from_rgb(78, 52, 28).lerp_to_gamma(ORANGE, lit);
            p.circle_filled(c, R, fill);
            let ring = Color32::from_rgb(156, 98, 44).lerp_to_gamma(ORANGE_LIT, lit);
            p.circle_stroke(c, R, Stroke::new(2.4, ring));
            let num = Color32::from_rgb(226, 190, 140).lerp_to_gamma(Color32::from_rgb(255, 250, 240), lit);
            p.text(c, Align2::CENTER_CENTER, format!("{}", i + 1), FontId::proportional(13.0), num);
        } else {
            // Upcoming: quiet slate disc with its number.
            let fill = if hovered[i] { GREY } else { SLATE };
            let ring = if hovered[i] { MUTED } else { GREY };
            p.circle_filled(c, R, fill);
            p.circle_stroke(c, R, Stroke::new(1.5, ring));
            p.text(c, Align2::CENTER_CENTER, format!("{}", i + 1), FontId::proportional(13.0), MUTED);
        }
    }
    clicked
}

/// A translucent halo colour: `c`'s rgb with the given alpha (`c` is an opaque palette colour).
fn glow(c: Color32, alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), alpha)
}

/// A clockwise arc of `upto` turns (0..=1) around `c`, starting at 12 o'clock.
fn paint_arc(p: &egui::Painter, c: Pos2, r: f32, upto: f32, stroke: Stroke) {
    let n = ((upto * 56.0).ceil() as usize).max(2);
    let pts: Vec<Pos2> = (0..=n)
        .map(|k| {
            let a = -std::f32::consts::FRAC_PI_2 + std::f32::consts::TAU * upto * k as f32 / n as f32;
            c + Vec2::new(a.cos(), a.sin()) * r
        })
        .collect();
    p.add(egui::Shape::line(pts, stroke));
}

/// A crisp vector tick centred at `c` (doesn't rely on a bundled font carrying ✓).
fn paint_check(p: &egui::Painter, c: Pos2, size: f32, color: Color32) {
    let s = Stroke::new(2.0, color);
    let a = c + Vec2::new(-0.42 * size, 0.02 * size);
    let b = c + Vec2::new(-0.10 * size, 0.34 * size);
    let d = c + Vec2::new(0.46 * size, -0.34 * size);
    p.line_segment([a, b], s);
    p.line_segment([b, d], s);
}

/// Clean painted stand-in when a step image is missing or can't be decoded.
fn paint_fallback(p: &egui::Painter, card: Rect, step: usize) {
    let c = card.center();
    let r = (card.height() * 0.16).clamp(28.0, 54.0);
    let circle = c - Vec2::new(0.0, card.height() * 0.07);
    p.circle_filled(circle, r, CARD_HI);
    p.circle_stroke(circle, r, Stroke::new(2.0, ORANGE));
    p.text(circle, Align2::CENTER_CENTER, format!("{}", step + 1), FontId::proportional(r * 0.95), ORANGE);
    let text_y = c.y + r * 0.75 + card.height() * 0.06;
    p.text(
        Pos2::new(c.x, text_y),
        Align2::CENTER_CENTER,
        STEPS[step].title,
        FontId::proportional(16.0),
        TEXT,
    );
    p.text(
        Pos2::new(c.x, text_y + 22.0),
        Align2::CENTER_CENTER,
        "Illustration indisponible",
        FontId::proportional(12.0),
        MUTED,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn step_images_decode_with_the_embedded_png_decoder() {
        assert_eq!(STEP_IMAGES.len(), STEP_COUNT);
        for (i, img) in STEP_IMAGES.iter().enumerate() {
            let icon = eframe::icon_data::from_png_bytes(img)
                .unwrap_or_else(|e| panic!("step {} image doesn't decode: {e}", i + 1));
            assert!(icon.width > 0 && icon.height > 0, "step {} is empty", i + 1);
            assert_eq!(icon.rgba.len(), (icon.width * icon.height * 4) as usize, "step {}", i + 1);
        }
    }

    #[test]
    fn navigation_keeps_prev_for_the_crossfade_and_clamps() {
        let mut s = Splash::new(true);
        assert!(s.open && s.step == 0 && s.prev.is_none());
        s.goto(2, 10.0);
        assert_eq!((s.step, s.prev, s.fade_start), (2, Some(0), 10.0));
        s.progress = 0.5;
        s.goto(2, 20.0); // same step: no new crossfade, but the chrono restarts
        assert_eq!((s.step, s.prev, s.fade_start), (2, Some(0), 10.0));
        assert_eq!((s.shown_at, s.progress), (Some(20.0), 0.0));
        s.goto(99, 30.0);
        assert_eq!((s.step, s.prev, s.fade_start), (STEP_COUNT - 1, Some(2), 30.0));
        // Reopening resets to step 1, playing, with the startup splash re-enabled.
        s.open = false;
        s.show_at_startup = false;
        s.auto_play = false;
        s.progress = 0.7;
        s.reopen();
        assert!(s.open && s.show_at_startup && s.auto_play && s.prev.is_none());
        assert_eq!((s.step, s.progress), (0, 0.0));
    }
}
