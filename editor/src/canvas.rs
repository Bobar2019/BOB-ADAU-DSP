//! The schematic canvas: drawing, pan/zoom, selection, wiring and deletion.

use super::*;
use sigma100::native::MeterMode;

/// Maximum zoom-in factor (shared by the zoom clamp and text reference size).
pub(crate) const ZOOM_MAX: f32 = 3.0;

/// Perpendicular distance from point `p` to segment `a`-`b`.
pub(crate) fn dist_point_segment(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let len2 = ab.length_sq();
    let t = if len2 <= f32::EPSILON { 0.0 } else { ((p - a).dot(ab) / len2).clamp(0.0, 1.0) };
    p.distance(a + ab * t)
}

/// Compact a pin label for on-node display: a two-word `"<X> In"`/`"<X> Out"` drops its prefix
/// ("Filter In" -> "In", "Filter Out" -> "Out"). Multi-word labels (e.g. "Low Pass Out") are
/// left intact so distinct pins stay distinguishable.
pub(crate) fn short_pin(label: &str) -> String {
    let toks: Vec<&str> = label.split_whitespace().collect();
    if toks.len() == 2 && (toks[1] == "In" || toks[1] == "Out") {
        return toks[1].to_string();
    }
    label.to_string()
}

/// Level in dBFS of a Native.LevelMeter readback word `val` (the linear level word).
/// RMS mode stores the mean square of the signal (DC 0.5 → 0.25), so 10·log10; Peak mode stores
/// |x|, so 20·log10.
pub(crate) fn level_meter_db(val: f64, mode: MeterMode) -> f64 {
    let v = val.max(1e-9);
    match mode {
        MeterMode::Rms => 10.0 * v.log10(),
        MeterMode::Peak => 20.0 * v.log10(),
    }
}

/// How long a LevelMeter's peak reading is held before it starts falling back toward the live
/// reading (seconds).
pub(crate) const PEAK_HOLD_SECS: f32 = 1.2;
/// How fast the held peak falls back once its hold elapsed (dB per second).
pub(crate) const PEAK_FALL_DB_PER_SEC: f32 = 24.0;

/// Peak-hold state of one LevelMeter block: the highest recent dBFS reading `peak_db`, when it
/// was set (`held_at`), and the timestamp of the last update (`last_tick`, for the fall rate).
/// Instant-based, so the hold/fall don't depend on frame timing.
#[derive(Clone, Copy, Debug)]
pub(crate) struct PeakHold {
    pub(crate) peak_db: f32,
    pub(crate) held_at: std::time::Instant,
    pub(crate) last_tick: std::time::Instant,
}

impl PeakHold {
    pub(crate) fn new(now: std::time::Instant, db: f32) -> Self {
        PeakHold { peak_db: db, held_at: now, last_tick: now }
    }

    /// Advance with the live reading `current_db` at `now`. A reading at or above the held peak
    /// takes over as the new peak and restarts the hold; otherwise, once [`PEAK_HOLD_SECS`] have
    /// elapsed since the peak was set, the peak falls toward `current_db` at
    /// [`PEAK_FALL_DB_PER_SEC`]. Returns true while the peak sits above the live reading (held or
    /// still falling), i.e. the caller should keep repainting until it settles.
    pub(crate) fn update(&mut self, current_db: f32, now: std::time::Instant) -> bool {
        // A non-finite reading (no signal at all) is floor level, so a silence can't make the
        // peak fall forever.
        let current_db = if current_db.is_finite() { current_db } else { -120.0 };
        let dt = now.saturating_duration_since(self.last_tick).as_secs_f32();
        self.last_tick = now;
        if current_db >= self.peak_db {
            self.peak_db = current_db;
            self.held_at = now;
            return false;
        }
        let held = now.saturating_duration_since(self.held_at).as_secs_f32();
        if held >= PEAK_HOLD_SECS {
            self.peak_db = (self.peak_db - PEAK_FALL_DB_PER_SEC * dt).max(current_db);
        }
        self.peak_db > current_db
    }
}

/// Colour of the peak-hold marker: red at clipping (≥ −0.5 dBFS), bright yellow/white below.
pub(crate) fn peak_marker_colour(peak_db: f32) -> Color32 {
    if peak_db >= -0.5 {
        Color32::from_rgb(255, 70, 60)
    } else {
        Color32::from_rgb(255, 248, 190)
    }
}

/// Draw the VU bar of a Native.LevelMeter inside `bar` (screen coords) for a level `db` in dBFS
/// (`None` when no reading is available, shown as `none_label`): a −60..0 dBFS scale, green up to
/// −12 dBFS, orange up to −6 dBFS, red above. `peak_db`, when a reading is on the −60..0 scale,
/// marks the held peak with a crisp 2 px line (see [`peak_marker_colour`]).
pub(crate) fn draw_vu_meter(
    p: &egui::Painter,
    bar: Rect,
    db: Option<f64>,
    peak_db: Option<f32>,
    zoom: f32,
    none_label: &str,
) {
    p.rect_filled(bar, 1.5 * zoom, Color32::from_gray(38));
    let db = db.unwrap_or(f64::NEG_INFINITY);
    let t = ((db + 60.0) / 60.0).clamp(0.0, 1.0) as f32;
    let col = if db > -6.0 {
        Color32::from_rgb(225, 70, 60)
    } else if db > -12.0 {
        Color32::from_rgb(235, 150, 50)
    } else {
        Color32::from_rgb(70, 180, 90)
    };
    let fill = Rect::from_min_size(bar.min, Vec2::new(bar.width() * t, bar.height()));
    p.rect_filled(fill, 1.5 * zoom, col);
    // The −12 and −6 dBFS colour thresholds.
    for mark in [-12.0, -6.0] {
        let x = bar.left() + bar.width() * ((mark + 60.0) / 60.0) as f32;
        p.line_segment(
            [Pos2::new(x, bar.top()), Pos2::new(x, bar.bottom())],
            Stroke::new(1.0_f32, Color32::from_gray(90)),
        );
    }
    // Peak-hold marker: a crisp 2 px vertical line at the held peak (off the scale below −60).
    if let Some(pk) = peak_db.filter(|v| v.is_finite() && *v > -60.0) {
        let x = bar.left() + bar.width() * ((pk + 60.0) / 60.0).clamp(0.0, 1.0);
        p.line_segment(
            [Pos2::new(x, bar.top()), Pos2::new(x, bar.bottom())],
            Stroke::new(2.0_f32, peak_marker_colour(pk)),
        );
    }
    p.rect(
        bar,
        1.5 * zoom,
        Color32::TRANSPARENT,
        Stroke::new(1.0_f32, Color32::from_gray(70)),
        egui::StrokeKind::Inside,
    );
    let label = if db <= -60.0 { none_label.to_string() } else { format!("{db:.0} dB") };
    draw_text(
        p,
        bar.right_center() + Vec2::new(-4.0 * zoom, 0.0),
        egui::Align2::RIGHT_CENTER,
        label,
        8.0,
        zoom,
        Color32::from_gray(235),
        true,
    );
}

/// Size (world units at zoom 1) of a LevelMeter block's bottom-right resize grip.
const VU_GRIP: f32 = 12.0;

/// Screen rect of a LevelMeter block's bottom-right resize grip inside `srect`.
fn vu_grip_rect(srect: Rect, z: f32) -> Rect {
    Rect::from_min_size(srect.max - Vec2::splat(VU_GRIP * z), Vec2::splat(VU_GRIP * z))
}

/// Draw the LevelMeter block's resize grip: three short diagonal lines in the corner.
fn draw_vu_grip(p: &egui::Painter, rect: Rect, hot: bool, z: f32) {
    let col = if hot { Color32::from_rgb(210, 225, 245) } else { Color32::from_gray(140) };
    let pad = 3.0 * z;
    let span = (rect.width() - pad).max(0.0);
    for k in [0.4_f32, 0.66, 0.92] {
        let d = span * k;
        let a = Pos2::new(rect.right() - pad - d, rect.bottom() - pad);
        let b = Pos2::new(rect.right() - pad, rect.bottom() - pad - d);
        p.line_segment([a, b], Stroke::new((1.4 * z).max(1.0), col));
    }
}

/// Draw a compact live-readback meter at `tl` (top-left, screen coords), `w` px wide, for value `v`
/// interpreted per `kind`, scaled by `zoom`. Subtle, reusing the canvas' dark palette:
///   • `Signal`: a level bar in dBFS (−60..0), green→amber→red, with a "-xx.x dB" number.
///   • `Ratio`:  a 0..1 gain-reduction bar (full = no reduction), with the linear value.
///   • `Flag`:   a lit/unlit indicator dot with "ON"/"off".
pub(crate) fn draw_meter(
    p: &egui::Painter,
    tl: Pos2,
    w: f32,
    v: f64,
    kind: compile::ReadbackKind,
    zoom: f32,
) {
    use compile::ReadbackKind;
    let h = 7.0 * zoom;
    let bar = Rect::from_min_size(tl, Vec2::new(w, h));
    match kind {
        ReadbackKind::Flag => {
            let on = v.abs() > 1e-6;
            let col = if on { Color32::from_rgb(230, 90, 70) } else { Color32::from_gray(70) };
            p.circle_filled(tl + Vec2::new(3.0 * zoom, h * 0.5), 3.5 * zoom, col);
            draw_text(
                p,
                tl + Vec2::new(10.0 * zoom, -zoom),
                egui::Align2::LEFT_TOP,
                if on { "ON".into() } else { "off".into() },
                9.0,
                zoom,
                if on { Color32::from_rgb(255, 150, 120) } else { Color32::from_gray(130) },
                true,
            );
        }
        ReadbackKind::Index => {
            draw_text(
                p,
                tl + Vec2::new(0.0, -zoom),
                egui::Align2::LEFT_TOP,
                format!("#{}", compile::CompiledProgram::decode_index(v)),
                9.0,
                zoom,
                Color32::from_gray(190),
                true,
            );
        }
        ReadbackKind::Ratio => {
            // Gain multiplier ≤ 1; show the bar as fraction of unity, and the number.
            let frac = (v.clamp(0.0, 1.0)) as f32;
            p.rect_filled(bar, 1.5 * zoom, Color32::from_gray(38));
            let fill = Rect::from_min_size(bar.min, Vec2::new(bar.width() * frac, h));
            // more reduction (smaller ratio) → warmer colour
            let col = gain_color((v.max(1e-4)).log10() * 20.0, -60.0, 0.0);
            p.rect_filled(fill, 1.5 * zoom, col);
            p.rect(
                bar,
                1.5 * zoom,
                Color32::TRANSPARENT,
                Stroke::new(1.0_f32, Color32::from_gray(70)),
                egui::StrokeKind::Inside,
            );
            draw_text(
                p,
                bar.right_top() + Vec2::new(3.0 * zoom, -zoom),
                egui::Align2::LEFT_TOP,
                format!("{v:.2}×"),
                9.0,
                zoom,
                Color32::from_gray(190),
                true,
            );
        }
        ReadbackKind::Signal => {
            // Level in dBFS from the linear 5.23 sample magnitude.
            let mag = v.abs().max(1e-9);
            let db = 20.0 * mag.log10();
            let t = ((db + 60.0) / 60.0).clamp(0.0, 1.0) as f32;
            p.rect_filled(bar, 1.5 * zoom, Color32::from_gray(38));
            let fill = Rect::from_min_size(bar.min, Vec2::new(bar.width() * t, h));
            p.rect_filled(fill, 1.5 * zoom, gain_color(db, -60.0, 0.0));
            p.rect(
                bar,
                1.5 * zoom,
                Color32::TRANSPARENT,
                Stroke::new(1.0_f32, Color32::from_gray(70)),
                egui::StrokeKind::Inside,
            );
            draw_text(
                p,
                bar.right_top() + Vec2::new(3.0 * zoom, -zoom),
                egui::Align2::LEFT_TOP,
                format!("{db:.0} dB"),
                9.0,
                zoom,
                Color32::from_gray(190),
                true,
            );
        }
    }
}

/// Draw canvas text that scales *smoothly* with zoom, stays sharp, and never hitches. epaint quantizes
/// both a glyph's raster bitmap AND its layout advance to the integer raster size (font.rs:311), so
/// laying text out at `base*zoom` per frame both (a) snaps positions to the pixel grid (stepping) and
/// (b) re-rasterizes a new glyph set every frame while zooming (atlas churn -> freezes). Instead we lay
/// each label out ONCE at a fixed reference size `base*ZOOM_MAX` (independent of the current zoom, so
/// glyphs are rasterized once and cached), then uniformly scale that fixed galley by `zoom/ZOOM_MAX`.
/// A fixed layout scaled continuously = zero stepping; reference == the max size = always downsampled
/// (never blurry-upscaled within the zoom range).
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_text(
    p: &egui::Painter,
    pos: Pos2,
    align: egui::Align2,
    text: String,
    base_px: f32,
    zoom: f32,
    color: Color32,
    mono: bool,
) {
    let ref_size = base_px * ZOOM_MAX;
    let font = if mono { egui::FontId::monospace(ref_size) } else { egui::FontId::proportional(ref_size) };
    let galley = p.layout_no_wrap(text, font, color);
    let scale = zoom / ZOOM_MAX;
    let disp = galley.size() * scale;
    let ox = match align.x() {
        egui::Align::Min => 0.0,
        egui::Align::Center => disp.x * 0.5,
        egui::Align::Max => disp.x,
    };
    let oy = match align.y() {
        egui::Align::Min => 0.0,
        egui::Align::Center => disp.y * 0.5,
        egui::Align::Max => disp.y,
    };
    let tl = pos - Vec2::new(ox, oy);
    let mut shape = egui::Shape::Text(egui::epaint::TextShape::new(tl, galley, color));
    shape.transform(egui::emath::TSTransform::new(tl.to_vec2() * (1.0 - scale), scale)); // scale about tl
    p.add(shape);
}

impl App {
    /// Delete all selected nodes and wires (plus any wire touching a deleted node), then re-index.
    pub(crate) fn delete_selection(&mut self) {
        use std::collections::HashSet;
        // A container goes with everything inside it.
        let del_n: HashSet<usize> = self
            .sel_nodes
            .iter()
            .filter(|&&i| i < self.nodes.len())
            .flat_map(|&i| self.with_descendants(i))
            // A switch's ports are shared by its cases: deleting one deletes it everywhere.
            .flat_map(|i| std::iter::once(i).chain(self.port_siblings(i)))
            .collect();
        let del_w: HashSet<usize> = self.sel_wires.iter().copied().collect();
        if del_n.is_empty() && del_w.is_empty() {
            return;
        }
        let mut wi = 0;
        self.wires.retain(|_| {
            wi += 1;
            !del_w.contains(&(wi - 1))
        });
        self.remove_nodes(&del_n);
        self.sel_nodes.clear();
        self.refresh_groups();
        self.fix_scope();
    }

    /// Closest wire index to a screen point within `w2s`, if within `tol` px.
    pub(crate) fn wire_at(&self, p: Pos2, w2s: &impl Fn(Pos2) -> Pos2, tol: f32) -> Option<usize> {
        let mut best: Option<(usize, f32)> = None;
        for (wi, w) in self.wires.iter().enumerate() {
            if w.from.0 >= self.nodes.len() || w.to.0 >= self.nodes.len() || !self.in_scope(w.to.0) {
                continue;
            }
            let Some(pts) = self.wire_points(w) else { continue };
            let pts: Vec<Pos2> = pts.into_iter().map(w2s).collect();
            let d = pts.windows(2).map(|s| dist_point_segment(p, s[0], s[1])).fold(f32::MAX, f32::min);
            if d <= tol && best.is_none_or(|(_, bd)| d < bd) {
                best = Some((wi, d));
            }
        }
        best.map(|(wi, _)| wi)
    }

    /// Draw + interact with the node graph. Single world->screen transform
    /// (`screen = canvas.min + pan + world*zoom`); zoom eases toward a target for smooth motion. Boxes
    /// scale continuously (vector) and text scales continuously via `draw_text` (super-sampled), so the
    /// whole canvas zooms smoothly without the glyph-size "stepping".
    pub(crate) fn draw_canvas(&mut self, ui: &mut egui::Ui) {
        // What the breadcrumb bar (when a sub-diagram is open) leaves: it must keep its clicks.
        let canvas = ui.available_rect_before_wrap();
        self.canvas_view = Some(canvas);
        let cmin = canvas.min;
        let painter = ui.painter_at(canvas);

        // Only the diagram being shown (the top level or an open sub-diagram) is drawn.
        let visible: Vec<usize> = (0..self.nodes.len()).filter(|&i| self.in_scope(i)).collect();
        // Fit view to content (first frame after load / on request).
        if self.needs_fit && visible.is_empty() {
            // Nothing to fit: reset to 100% so the first placed cell isn't fitted to fill the view.
            self.zoom = 1.0;
            self.zoom_target = 1.0;
            self.pan = Vec2::ZERO;
            self.needs_fit = false;
        }
        if visible.is_empty() {
            let text = if self.scope.is_empty() {
                "Empty project\n\n\
                 Drag cells from the Toolbox (or click them) to place them.\n\
                 Add an Input and an Output, then wire by dragging\n\
                 from an output pin (right side) to an input pin (left side)."
            } else {
                "Empty sub-diagram\n\n\
                 Place cells here, plus Port In / Port Out nodes (Toolbox) for the\n\
                 signals entering and leaving it: they become the container's pins."
            };
            painter.text(
                canvas.center(),
                egui::Align2::CENTER_CENTER,
                text,
                egui::FontId::proportional(15.0),
                Color32::from_gray(120),
            );
        }
        if self.needs_fit && !visible.is_empty() {
            let (mut mnx, mut mny, mut mxx, mut mxy) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
            for &i in &visible {
                let r = self.nodes[i].rect();
                mnx = mnx.min(r.min.x);
                mny = mny.min(r.min.y);
                mxx = mxx.max(r.max.x);
                mxy = mxy.max(r.max.y);
            }
            let bb = Rect::from_min_max(Pos2::new(mnx, mny), Pos2::new(mxx, mxy)).expand(40.0);
            let z = ((canvas.width() / bb.width()).min(canvas.height() / bb.height()) * 0.9).clamp(0.3, 1.5);
            self.zoom = z;
            self.zoom_target = z;
            self.pan = (canvas.center() - cmin) - bb.center().to_vec2() * z;
            self.needs_fit = false;
        }

        let cursor = ui.input(|i| i.pointer.hover_pos());

        // ---- input: RIGHT-drag = pan; scroll/pinch over canvas = zoom (feeds a target) ----
        let bg = ui.interact(canvas, ui.scope_id().with("canvas_bg"), Sense::click_and_drag());
        // drop a toolbox item onto the canvas -> spawn at the drop position (world coords)
        if let Some(sp) = bg.dnd_release_payload::<Spawn>() {
            if let Some(c) = cursor {
                let world = ((c - (cmin + self.pan)) / self.zoom).to_pos2();
                self.spawn_at((*sp).clone(), world);
            }
        }
        // Only when the canvas itself is under the pointer (not a window floating over it).
        let over = ui.rect_contains_pointer(canvas);
        if let Some(c) = cursor {
            if over
                && canvas.contains(c)
                && ui.input(|i| i.pointer.button_down(egui::PointerButton::Secondary))
            {
                self.pan += ui.input(|i| i.pointer.delta());
            }
        }
        if let Some(c) = cursor {
            if over && canvas.contains(c) {
                let (zd, scroll) = ui.input(|i| (i.zoom_delta(), i.smooth_scroll_delta.y));
                let factor = zd * (scroll * 0.0015).exp();
                if factor != 1.0 {
                    self.zoom_target = (self.zoom_target * factor).clamp(0.3, ZOOM_MAX);
                    self.anchor_s = c;
                    self.anchor_w = ((c - (cmin + self.pan)) / self.zoom).to_pos2();
                }
            }
        }

        // View-menu zoom: ease toward the requested level about the canvas centre.
        if let Some(z) = self.zoom_cmd.take() {
            self.zoom_target = z.clamp(0.3, ZOOM_MAX);
            self.anchor_s = canvas.center();
            self.anchor_w = ((canvas.center() - (cmin + self.pan)) / self.zoom).to_pos2();
        }

        // ---- ease zoom toward target, pinning the anchor world-point under the cursor ----
        let animating = (self.zoom - self.zoom_target).abs() > 1e-4;
        // While zooming, don't snap text/line positions to the pixel grid — that per-frame rounding is
        // what makes moving text jitter. Re-enable at rest so the static view is pixel-crisp.
        ui.ctx().tessellation_options_mut(|o| {
            o.round_text_to_pixels = !animating;
            o.round_line_segments_to_pixels = !animating;
        });
        if animating {
            let dt = ui.input(|i| i.stable_dt).clamp(0.0, 0.05);
            let t = 1.0 - (-dt * 16.0).exp();
            self.zoom += (self.zoom_target - self.zoom) * t;
            if (self.zoom - self.zoom_target).abs() < 1e-3 {
                self.zoom = self.zoom_target;
            }
            self.pan = (self.anchor_s - cmin) - self.anchor_w.to_vec2() * self.zoom;
            ui.ctx().request_repaint();
        }

        let z = self.zoom;
        let origin = cmin + self.pan;
        let w2s = |w: Pos2| origin + w.to_vec2() * z;

        // wires (under nodes) — selected ones highlighted; 90° wires get draggable segment handles
        for (wi, w) in self.wires.iter().enumerate() {
            if w.from.0 >= self.nodes.len() || w.to.0 >= self.nodes.len() || !self.in_scope(w.to.0) {
                continue;
            }
            let Some(pts) = self.wire_points(w) else { continue };
            let pts: Vec<Pos2> = pts.into_iter().map(w2s).collect();
            let selected = self.sel_wires.contains(&wi);
            let (col, wdt) = if selected {
                (Color32::from_rgb(120, 200, 255), 3.5 * z)
            } else {
                (Color32::from_rgb(230, 200, 60), 2.0 * z)
            };
            painter.add(egui::Shape::line(
                route::rounded(&pts, route::CORNER_RADIUS * z),
                Stroke::new(wdt, col),
            ));
            // Segment grab handles — drawn ONLY on the selected wire (dragging is handled via `bg`
            // below, not a widget, so it doesn't intercept clicks/double-clicks on the segment).
            if selected && w.elbow {
                for s in pts.windows(2).filter(|s| s[0].distance(s[1]) > 12.0) {
                    let mid = s[0] + (s[1] - s[0]) * 0.5;
                    painter.circle_filled(mid, (3.0 * z).clamp(3.0, 5.0), Color32::from_rgb(120, 200, 255));
                }
                if let Some((_, horizontal)) = cursor.and_then(|c| self.route_segment_at(wi, c, &w2s)) {
                    ui.ctx().set_cursor_icon(if horizontal {
                        egui::CursorIcon::ResizeVertical
                    } else {
                        egui::CursorIcon::ResizeHorizontal
                    });
                }
            }
        }

        let engine_ids = self.engine_ids();
        let mut enter: Option<usize> = None; // a container double-clicked open
        let mut tab_click: Option<(usize, usize)> = None; // a switch's case tab clicked: make it active
        let mut pins: Vec<(usize, usize, bool, Pos2)> = Vec::new(); // (node, pin, is_output, screen pos)
        let mut wire_started: Option<(usize, usize, bool)> = None;
        let mut wire_released = false;
        let mut group_delta: Option<Vec2> = None; // world-space delta to apply to all selected nodes
                                                  // Ctrl (⌘ on macOS) + click / marquee adds to or toggles the selection instead of replacing it.
        let additive = ui.input(|i| i.modifiers.command);
        for &i in &visible {
            let srect = Rect::from_min_size(w2s(self.nodes[i].pos), self.nodes[i].size() * z);
            let selected = self.sel_nodes.contains(&i);
            let resp =
                ui.interact(srect, egui::Id::unique(("node", self.nodes[i].id)), Sense::click_and_drag());
            // A LevelMeter block carries a resize grip in its bottom-right corner: it is created
            // after the node's own interaction (egui hands the pointer to the later-registered
            // widget) and `on_grip` keeps the node itself from moving / selecting under the press.
            // Dragging the grip resizes the block (clamped); double-clicking it returns to the
            // default size.
            let grip_rect = self.nodes[i].is_level_meter().then(|| vu_grip_rect(srect, z));
            let on_grip = grip_rect.zip(cursor).is_some_and(|(r, c)| r.contains(c));
            let mut grip_hot = false;
            if let Some(gr) = grip_rect {
                let grip = ui.interact(
                    gr,
                    egui::Id::unique(("vu_resize", self.nodes[i].id)),
                    Sense::click_and_drag(),
                );
                grip_hot = grip.hovered() || grip.dragged();
                if grip_hot {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeNwSe);
                }
                if grip.dragged_by(egui::PointerButton::Primary) {
                    let want = self.nodes[i].size() + grip.drag_delta() / z;
                    self.nodes[i].size_override = Some(clamp_vu_meter_size(want));
                }
                if grip.double_clicked() {
                    self.nodes[i].size_override = None;
                }
            }
            // Dragging MOVES the node but does NOT change the property selection — so the Properties
            // panel / pop-out only open on a clean click release, never mid-drag. A drag on a node
            // that's part of the selection moves the whole group; a drag on any other node moves just
            // that node, leaving the current selection (and shown properties) untouched.
            if !on_grip && resp.dragged_by(egui::PointerButton::Primary) {
                let d = resp.drag_delta() / z;
                if self.sel_nodes.contains(&i) {
                    group_delta = Some(d);
                } else {
                    self.nodes[i].pos += d;
                }
            }
            // click release selects the node → opens its properties in the side panel
            if !on_grip && resp.clicked() {
                if additive {
                    toggle(&mut self.sel_nodes, i);
                } else {
                    self.sel_nodes = vec![i];
                    self.sel_wires.clear();
                }
            }
            // double-click opens a sub-diagram, or pops the node's properties out into a window
            if !on_grip && resp.double_clicked() {
                if matches!(self.nodes[i].kind, Kind::Group) {
                    enter = Some(i);
                } else {
                    let id = self.nodes[i].id;
                    if !self.popups.contains(&id) {
                        self.popups.push(id);
                    }
                }
            }

            let selected = selected || self.sel_nodes.contains(&i);
            // Live-state colour code: green border = THIS node is actually loaded in the device's
            // RAM right now (in `on_device`, i.e. covered by the last download / live push) and we're
            // connected. A node you just added is NOT green until the next download completes. Cyan =
            // it's loaded AND has a live readback meter being polled.
            let on_dev = self.dev_comms_ok && self.on_device.contains(&self.nodes[i].id);
            let is_live = on_dev;
            let cell = engine_ids[i];
            let is_metered =
                on_dev && self.meters && cell.is_some_and(|e| self.meter_kinds.keys().any(|(c, _)| *c == e));
            let fill = match (selected, &self.nodes[i].kind) {
                (true, _) => Color32::from_rgb(60, 70, 95),
                (false, Kind::Group) => Color32::from_rgb(52, 46, 66),
                (false, Kind::PortIn { .. } | Kind::PortOut { .. }) => Color32::from_rgb(40, 54, 56),
                _ => Color32::from_rgb(45, 48, 58),
            };
            let (border_col, border_w) = if selected {
                (Color32::from_rgb(120, 200, 255), 2.0 * z)
            } else if is_metered {
                (Color32::from_rgb(90, 200, 255), 1.6 * z) // cyan — metered live
            } else if is_live {
                (Color32::from_rgb(90, 210, 110), 1.6 * z) // green — downloaded / live on device
            } else {
                (Color32::from_gray(150), 1.0 * z)
            };
            // A container reads as a stack of diagrams (a second frame peeking out behind it).
            if matches!(self.nodes[i].kind, Kind::Group) {
                let back = srect.translate(Vec2::splat(4.0 * z));
                painter.rect(
                    back,
                    4.0 * z,
                    Color32::from_rgb(40, 36, 52),
                    Stroke::new(1.0 * z, Color32::from_rgb(150, 130, 190)),
                    egui::StrokeKind::Inside,
                );
            }
            painter.rect(srect, 4.0 * z, fill, Stroke::new(border_w, border_col), egui::StrokeKind::Inside);
            draw_text(
                &painter,
                srect.left_top() + Vec2::new(8.0, 6.0) * z,
                egui::Align2::LEFT_TOP,
                self.nodes[i].title(),
                15.0,
                z,
                Color32::WHITE,
                false,
            );
            // Hardware warnings (MP pin conflicts) on this block: a badge with the notes on hover.
            let hw_notes = self.node_hw_notes(i);
            if !hw_notes.is_empty() {
                // Just above the block's top-right corner, clear of the title.
                let at = srect.right_top() + Vec2::new(-8.0 * z, -9.0 * z);
                painter.circle_filled(at, 6.5 * z, Color32::from_rgb(235, 175, 60));
                draw_text(
                    &painter,
                    at,
                    egui::Align2::CENTER_CENTER,
                    "!".into(),
                    11.0,
                    z,
                    Color32::from_rgb(40, 30, 10),
                    false,
                );
                ui.interact(
                    Rect::from_center_size(at, Vec2::splat(14.0 * z)),
                    egui::Id::unique(("hw_note", self.nodes[i].id)),
                    Sense::hover(),
                )
                .on_hover_text(hw_notes.join("\n"));
            }
            // The case / input the selector picks: read back from the board, or simulated.
            let lit = if self.node_selector(i).is_some() { self.lit_case(i) } else { None };
            // Corner badge (top-right) so the live/metered state shows even when selected.
            if is_metered || is_live {
                let dcol = if is_metered {
                    Color32::from_rgb(90, 200, 255)
                } else {
                    Color32::from_rgb(90, 210, 110)
                };
                painter.circle_filled(srect.right_top() + Vec2::new(-7.0 * z, 7.0 * z), 3.2 * z, dcol);
            }
            // A switch's case tabs along its bottom edge: the active case is lit; click one to make it
            // active. Double-clicking the block opens the active case.
            if let Some(d) = self.nodes[i].switch.clone() {
                let budget = self.switch_budget(i);
                let row = Rect::from_min_max(
                    Pos2::new(srect.left() + 4.0 * z, srect.bottom() - SWITCH_TABS_H * z),
                    Pos2::new(srect.right() - 4.0 * z, srect.bottom() - 3.0 * z),
                );
                let n = d.cases.len();
                let w = row.width() / n as f32;
                for c in 0..n {
                    let r = Rect::from_min_size(
                        row.min + Vec2::new(w * c as f32, 0.0),
                        Vec2::new(w, row.height()),
                    )
                    .shrink2(Vec2::new(1.0 * z, 0.0));
                    // With a Case pin, the pin chooses at run time: no case is lit.
                    let active = d.panel() && c == d.active() as usize;
                    let tr =
                        ui.interact(r, egui::Id::unique(("case_tab", self.nodes[i].id, c)), Sense::click());
                    let col = if active {
                        Color32::from_rgb(120, 96, 170)
                    } else if tr.hovered() {
                        Color32::from_rgb(70, 62, 92)
                    } else {
                        Color32::from_rgb(56, 50, 72)
                    };
                    painter.rect_filled(r, 3.0 * z, col);
                    let lit_here = lit.filter(|&(k, _)| k == c).map(|(_, how)| how);
                    if let Some(how) = lit_here {
                        painter.rect_stroke(
                            r,
                            3.0 * z,
                            Stroke::new(2.0 * z, how.color()),
                            egui::StrokeKind::Inside,
                        );
                    }
                    let name = d.case_name(c);
                    let label = if name.chars().count() * 7 > (w / z) as usize {
                        format!("{}", c + 1)
                    } else {
                        name.clone()
                    };
                    draw_text(
                        &painter,
                        r.center(),
                        egui::Align2::CENTER_CENTER,
                        label,
                        11.0,
                        z,
                        Color32::WHITE,
                        false,
                    );
                    let cost = budget
                        .as_ref()
                        .and_then(|(cases, _)| cases.get(c))
                        .map(|w| {
                            let pct = |used: u32, size: usize| (used as usize * 100).div_ceil(size);
                            format!(
                                "\nUses {}% of the DSP program, {}% of its memory",
                                pct(w[0], sigma100::asm::MAX_INSTRUCTIONS),
                                pct(w[1], sigma100::asm::DATA_RAM_SIZE as usize)
                            )
                        })
                        .unwrap_or_default();
                    let state = if active {
                        "active; double-click the block to open it"
                    } else if !d.panel() {
                        d.chooser()
                    } else {
                        "click to make it active"
                    };
                    let lit_text = match lit_here {
                        Some(Lit::Live) => "\nPlaying on the board (read back)",
                        Some(Lit::Sim) => "\nSelected by the simulated pins / pot",
                        None => "",
                    };
                    let tr = tr.on_hover_text(format!("{name} ({state}){cost}{lit_text}"));
                    if tr.clicked() || tr.double_clicked() {
                        tab_click = Some((i, c));
                    }
                }
            }

            let (ins, outs) = (self.nodes[i].ins, self.nodes[i].outs);
            for p in 0..ins {
                let c = w2s(self.nodes[i].in_pin_pos(p));
                pins.push((i, p, false, c));
                let (lbl, tip) = self.nodes[i].pin_meta(true, p);
                let pr = ui
                    .interact(
                        Rect::from_center_size(c, Vec2::splat(14.0 * z)),
                        egui::Id::unique(("in", self.nodes[i].id, p)),
                        Sense::click_and_drag(),
                    )
                    .on_hover_text(tip);
                if pr.drag_started() {
                    wire_started = Some((i, p, false));
                }
                if pr.drag_stopped() {
                    wire_released = true;
                }
                let col = if pr.hovered() { Color32::LIGHT_GREEN } else { Color32::from_rgb(120, 200, 120) };
                painter.circle_filled(c, 4.0 * z, col);
                // An index mux's input the selector picks (board / simulation): ringed and coloured.
                let lit_pin = lit.filter(|&(k, _)| self.nodes[i].mux_input_of_pin(p) == Some(k)).map(|l| l.1);
                if let Some(how) = lit_pin {
                    painter.circle_stroke(c, 6.5 * z, Stroke::new(1.6 * z, how.color()));
                }
                draw_text(
                    &painter,
                    c + Vec2::new(7.0 * z, 0.0),
                    egui::Align2::LEFT_CENTER,
                    lbl,
                    11.0,
                    z,
                    lit_pin.map_or(Color32::from_gray(170), Lit::color),
                    true,
                );
            }
            for p in 0..outs {
                let c = w2s(self.nodes[i].out_pin_pos(p));
                pins.push((i, p, true, c));
                let (lbl, tip) = self.nodes[i].pin_meta(false, p);
                let pr = ui
                    .interact(
                        Rect::from_center_size(c, Vec2::splat(14.0 * z)),
                        egui::Id::unique(("out", self.nodes[i].id, p)),
                        Sense::click_and_drag(),
                    )
                    .on_hover_text(tip);
                if pr.drag_started() {
                    wire_started = Some((i, p, true));
                }
                if pr.drag_stopped() {
                    wire_released = true;
                }
                let col = if pr.hovered() { Color32::LIGHT_BLUE } else { Color32::from_rgb(120, 160, 220) };
                painter.circle_filled(c, 4.0 * z, col);
                draw_text(
                    &painter,
                    c + Vec2::new(-7.0 * z, 0.0),
                    egui::Align2::RIGHT_CENTER,
                    lbl,
                    11.0,
                    z,
                    Color32::from_gray(170),
                    true,
                );
                // Live meter on this output pin (only when Meters is on and this pin is a readback
                // tap). Keyed by (engine cell id, output-pin ordinal) — see `App::engine_ids` — and
                // readback taps use 1-based `pins_out` order.
                if self.meters {
                    if let Some((e, &v)) =
                        cell.and_then(|e| Some((e, self.meter_vals.get(&(e, (p + 1) as u16))?)))
                    {
                        let kind = self.readback_kind(e, (p + 1) as u16);
                        // Draw just to the RIGHT of the output pin, OUTSIDE the node body, so it never
                        // overlaps the pin labels / title (readback pins are usually unwired).
                        let bar_tl = c + Vec2::new(9.0 * z, -5.0 * z);
                        draw_meter(&painter, bar_tl, 48.0 * z, v, kind, z);
                    }
                }
            }
            // A level meter has no output pin: its VU bar sits inside the block, under the pin
            // row, fed by its "level" readback word (pin 0) while Meters is on. The bar fills the
            // room the block gives it, so it follows the resize grip.
            if let Some(sigma100::native::NativeBlock::LevelMeter(m)) = &self.nodes[i].native {
                let rows = self.nodes[i].ins.max(self.nodes[i].outs).max(1) as f32;
                let top = srect.top() + (34.0 + 16.0 * rows + 6.0) * z;
                let bottom = (srect.bottom() - 8.0 * z).max(top + 8.0 * z);
                let bar = Rect::from_min_max(
                    Pos2::new(srect.left() + 8.0 * z, top),
                    Pos2::new((srect.right() - 8.0 * z).max(srect.left() + 40.0 * z), bottom),
                );
                let db = if self.meters {
                    cell.and_then(|e| self.meter_vals.get(&(e, 0)).copied())
                        .map(|v| level_meter_db(v, m.mode) as f32)
                } else {
                    None
                };
                // Peak hold: a louder reading takes over and restarts the 1.2 s hold; past the
                // hold the peak falls back at ~24 dB/s toward the live reading. Keep repainting
                // while it sits above the reading.
                let peak = match db {
                    Some(cur) => {
                        let now = std::time::Instant::now();
                        let h =
                            self.vu_peak.entry(self.nodes[i].id).or_insert_with(|| PeakHold::new(now, cur));
                        if h.update(cur, now) {
                            ui.ctx().request_repaint();
                        }
                        Some(h.peak_db)
                    }
                    None => {
                        self.vu_peak.remove(&self.nodes[i].id);
                        None
                    }
                };
                // A real ADAU1701's control port can't read data RAM, where the level word lives:
                // a board is metered only through the Data Capture registers, so say so when Meters
                // can't run on this connection / program at all (see `App::meters_readable`).
                let none_label = if self.meters_readable() { "-∞ dB" } else { "sim only" };
                draw_vu_meter(&painter, bar, db.map(f64::from), peak, z, none_label);
                if let Some(gr) = grip_rect {
                    draw_vu_grip(&painter, gr, grip_hot, z);
                }
            }
        }

        // move the whole selection when a selected node is dragged
        if let Some(d) = group_delta {
            for n in self.sel_nodes.clone() {
                if n < self.nodes.len() {
                    self.nodes[n].pos += d;
                }
            }
            self.translate_routes(&self.sel_nodes.clone(), d);
        }

        // ---- LEFT-drag on empty space: drag a segment of the selected wire if the press lands on
        //      it, else marquee-select. Hit-test where the button went down, not where the pointer
        //      is once egui decides it's a drag (a few px later), or a quick drag misses the wire. ----
        if bg.drag_started_by(egui::PointerButton::Primary) {
            let press = ui.input(|i| i.pointer.press_origin()).or(cursor);
            self.route_drag = match (press, &self.sel_wires[..]) {
                (Some(p), &[wi]) => {
                    self.route_segment_at(wi, p, &w2s).and_then(|(seg, _)| self.begin_route_drag(wi, seg))
                }
                _ => None,
            };
            if self.route_drag.is_none() {
                self.marquee = cursor.map(|c| (c, c));
            }
        }
        if bg.dragged_by(egui::PointerButton::Primary) {
            if let Some(d) = self.route_drag {
                if let Some(c) = cursor {
                    self.drag_route(d, ((c - origin) / z).to_pos2(), z);
                }
            } else if let (Some(m), Some(c)) = (self.marquee.as_mut(), cursor) {
                m.1 = c;
            }
        }
        if bg.drag_stopped_by(egui::PointerButton::Primary) {
            if let Some(d) = self.route_drag.take() {
                self.end_route_drag(d);
            }
        }
        if let Some((a, b)) = self.marquee {
            let r = Rect::from_two_pos(a, b);
            painter.rect(
                r,
                0.0,
                Color32::from_rgba_unmultiplied(120, 200, 255, 30),
                Stroke::new(1.0_f32, Color32::from_rgb(120, 200, 255)),
                egui::StrokeKind::Inside,
            );
            if bg.drag_stopped_by(egui::PointerButton::Primary) {
                if !additive {
                    self.sel_nodes.clear();
                    self.sel_wires.clear();
                }
                for &i in &visible {
                    let nr = Rect::from_min_size(w2s(self.nodes[i].pos), self.nodes[i].size() * z);
                    if r.intersects(nr) && !self.sel_nodes.contains(&i) {
                        self.sel_nodes.push(i);
                    }
                }
                for (wi, w) in self.wires.iter().enumerate() {
                    if w.from.0 >= self.nodes.len() || w.to.0 >= self.nodes.len() || !self.in_scope(w.to.0) {
                        continue;
                    }
                    let mid = (w2s(self.nodes[w.from.0].out_pin_pos(w.from.1)).to_vec2()
                        + w2s(self.nodes[w.to.0].in_pin_pos(w.to.1)).to_vec2())
                        * 0.5;
                    if r.contains(mid.to_pos2()) && !self.sel_wires.contains(&wi) {
                        self.sel_wires.push(wi);
                    }
                }
                self.marquee = None;
            }
        }

        // ---- double-click a wire: toggle its routing between straight and 90° (elbow) ----
        if bg.double_clicked() {
            if let Some(c) = cursor {
                if let Some(wi) = self.wire_at(c, &w2s, 6.0) {
                    self.wires[wi].elbow = !self.wires[wi].elbow;
                    self.sel_wires = vec![wi];
                    self.sel_nodes.clear();
                }
            }
        }
        // ---- left-click on empty space: select a nearby wire, else clear selection ----
        else if bg.clicked() {
            if let Some(c) = cursor {
                match self.wire_at(c, &w2s, 6.0) {
                    Some(wi) if additive => toggle(&mut self.sel_wires, wi),
                    Some(wi) => {
                        self.sel_wires = vec![wi];
                        self.sel_nodes.clear();
                    }
                    None if additive => {}
                    None => {
                        self.sel_nodes.clear();
                        self.sel_wires.clear();
                    }
                }
            }
        }

        // ---- drag-to-connect: press a pin, drag, release on an opposite-direction pin ----
        if let Some(s) = wire_started {
            self.drag_wire = Some(s);
            self.marquee = None; // a pin drag isn't a marquee
        }
        if let Some((si, sp, s_out)) = self.drag_wire {
            let src =
                if s_out { w2s(self.nodes[si].out_pin_pos(sp)) } else { w2s(self.nodes[si].in_pin_pos(sp)) };
            // candidate target = nearest opposite-direction pin (different node) under the cursor
            let candidate = cursor.and_then(|c| {
                pins.iter()
                    .filter(|(ni, _, o, pos)| *o != s_out && *ni != si && pos.distance(c) <= 14.0 * z)
                    .min_by(|a, b| a.3.distance(c).total_cmp(&b.3.distance(c)))
                    .copied()
            });
            // preview line snaps to the candidate pin if hovering one, else follows the cursor
            let end = candidate.map(|(_, _, _, pos)| pos).or(cursor);
            if let Some(e) = end {
                painter.line_segment([src, e], Stroke::new(2.0 * z, Color32::from_rgb(200, 200, 210)));
            }
            // highlight the target dot
            if let Some((_, _, _, pos)) = candidate {
                painter.circle_filled(pos, 5.5 * z, Color32::WHITE);
                painter.circle_stroke(pos, 8.0 * z, Stroke::new(2.0 * z, Color32::WHITE));
            }
            if wire_released {
                if let Some((ti, tp, _, _)) = candidate {
                    let (from, to) = if s_out { ((si, sp), (ti, tp)) } else { ((ti, tp), (si, sp)) };
                    // An input takes exactly one signal (sum via an Adder/Mixer, not two wires):
                    // drop any existing wire into this input, then connect (i.e. replace).
                    self.wires.retain(|w| w.to != to);
                    self.wires.push(Wire { from, to, elbow: true, bend: None, route: Vec::new() });
                }
                self.drag_wire = None;
            }
            ui.ctx().request_repaint(); // keep the preview following the cursor
        }
        if let Some((s, c)) = tab_click {
            self.sel_nodes = vec![s];
            self.sel_wires.clear();
            let d = self.nodes[s].switch.as_ref();
            if let Some(d) = d.filter(|d| !d.panel()) {
                self.set_status(format!(
                    "This switch's case is {}; switch the selector to Panel to pick it here.",
                    d.chooser()
                ));
            } else if d.is_some_and(|d| d.active() as usize != c) {
                self.set_active_case(s, c);
                let name = self.nodes[s].switch.as_ref().map(|d| d.case_name(c)).unwrap_or_default();
                self.set_status(format!("Active case: {name}"));
            }
        } else if let Some(i) = enter {
            self.enter_group(i);
        }
    }
}

/// Add `i` to `sel` if absent, else remove it.
fn toggle(sel: &mut Vec<usize>, i: usize) {
    match sel.iter().position(|&x| x == i) {
        Some(p) => {
            sel.remove(p);
        }
        None => sel.push(i),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The readback word's dBFS: RMS is a mean square (10·log10), Peak an amplitude (20·log10).
    #[test]
    fn level_meter_db_follows_its_mode() {
        assert!((level_meter_db(0.25, MeterMode::Rms) + 6.0206).abs() < 1e-3, "mean square 0.25 is -6 dBFS");
        assert!((level_meter_db(0.5, MeterMode::Peak) + 6.0206).abs() < 1e-3, "|x| 0.5 is -6 dBFS");
        assert!(level_meter_db(1.0, MeterMode::Rms).abs() < 1e-9);
        assert!(level_meter_db(1.0, MeterMode::Peak).abs() < 1e-9);
        assert!((level_meter_db(0.5, MeterMode::Rms) + 3.0103).abs() < 1e-3);
        assert!(level_meter_db(0.0, MeterMode::Rms) < -60.0);
    }

    /// Peak hold: a louder reading takes over and restarts the 1.2 s hold, then the peak falls at
    /// 24 dB/s toward the live reading without dropping below it; clipping marks red.
    #[test]
    fn peak_hold_holds_then_falls() {
        use std::time::{Duration, Instant};
        let t0 = Instant::now();
        let mut h = PeakHold::new(t0, -12.0);
        // A louder reading takes over as the peak and restarts the hold.
        let t1 = t0 + Duration::from_millis(100);
        assert!(!h.update(-3.0, t1));
        assert_eq!(h.peak_db, -3.0);
        // Quieter input: the peak is held for 1.2 s (repaint asked while it's held)...
        let t2 = t1 + Duration::from_millis(1_000);
        assert!(h.update(-40.0, t2), "held peak asks for repaints");
        assert_eq!(h.peak_db, -3.0);
        // ...then falls at 24 dB/s toward the live reading: 0.3 s → 7.2 dB, 0.5 s → 12 dB.
        let t3 = t2 + Duration::from_millis(300);
        assert!(h.update(-40.0, t3));
        assert!((h.peak_db - (-10.2)).abs() < 1e-3, "0.3 s of fall is 7.2 dB, got {}", h.peak_db);
        let t4 = t3 + Duration::from_millis(500);
        assert!(h.update(-40.0, t4));
        assert!((h.peak_db - (-22.2)).abs() < 1e-3, "0.5 s more is 12 dB, got {}", h.peak_db);
        // ...and never drops below the live reading.
        let t5 = t4 + Duration::from_millis(1_000);
        assert!(!h.update(-40.0, t5));
        assert_eq!(h.peak_db, -40.0);
        // A reading at the peak itself resets the hold and needs no repaint.
        assert!(!h.update(-40.0, t5 + Duration::from_millis(10)));
        // Marker colour: red at clipping (≥ -0.5 dBFS), bright yellow below.
        let red = Color32::from_rgb(255, 70, 60);
        assert_eq!(peak_marker_colour(-0.5), red);
        assert_eq!(peak_marker_colour(0.0), red);
        assert_ne!(peak_marker_colour(-0.6), red);
    }
}
