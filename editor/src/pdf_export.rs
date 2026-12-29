//! Dependency-free vector PDF export of the current schematic (PDF 1.4, A4 landscape).
//!
//! The page is built straight from the editor model: white print background, a frame around the
//! page, the author/licence header line on top, blocks as rounded rectangles with a category-coloured
//! header band, ports as dots with their short labels, a compact parameter summary, wires as cubic
//! Bézier curves, and a French title block (cartouche) at the bottom (file name, block/wire counts,
//! ADAU1701 remaining memory words, creation date and time). No external crate is involved: the PDF
//! objects, xref table and content stream are assembled here byte for byte.

use super::*;
use crate::memory::{MemOverflow, MemStats, FREE_SPACE_MAX};
use sigma100::params;

/// A4 landscape page, in PDF points (1/72 inch).
const PAGE_W: f32 = 841.89;
const PAGE_H: f32 = 595.28;
/// Page frame inset and drawing-area side margins (points).
const FRAME_MARGIN: f32 = 14.0;
const MARGIN: f32 = 28.0;
/// Author / licence line at the top of the page and the rule drawn under it, from the page bottom.
const HEADER_TEXT: &str = "BOB ADAU DSP : crée par DERO DIDIER , licence MIT";
const HEADER_TEXT_Y: f32 = PAGE_H - 30.0;
const HEADER_RULE_Y: f32 = PAGE_H - 37.0;
/// Top edge of the drawing area (below the header rule), measured from the page bottom.
const CONTENT_TOP: f32 = HEADER_RULE_Y - 6.0;
/// Bottom title block (cartouche): height, top edge and the bottom of the drawing area above it.
const CART_H: f32 = 54.0;
const CART_TOP: f32 = FRAME_MARGIN + CART_H;
const CONTENT_BOTTOM: f32 = CART_TOP + 8.0;

/// PDF standard fonts used (WinAnsiEncoding).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Font {
    Helvetica,
    Courier,
    HelveticaBold,
}

impl Font {
    /// Resource name in the page's `/Font` dictionary.
    fn resource(self) -> &'static str {
        match self {
            Font::Helvetica => "F1",
            Font::Courier => "F2",
            Font::HelveticaBold => "F3",
        }
    }

    /// Advance width of one character, as a fraction of the font size (conservative Helvetica,
    /// exact Courier: every glyph is 600/1000 em).
    fn char_width(self, ch: char) -> f32 {
        let units = match self {
            Font::Courier => 600,
            Font::Helvetica => helvetica_width(ch, false),
            Font::HelveticaBold => helvetica_width(ch, true),
        };
        units as f32 / 1000.0
    }
}

/// Standard Helvetica / Helvetica-Bold ASCII advance widths (1/1000 em); accented WinAnsi glyphs
/// get a deliberate worst-case width so right-aligned or centred text never overflows.
fn helvetica_width(ch: char, bold: bool) -> u16 {
    if bold {
        match ch {
            ' ' => 278,
            '!' => 333,
            '"' => 474,
            '#' | '$' => 556,
            '%' => 889,
            '&' => 722,
            '\'' => 238,
            '(' | ')' => 333,
            '*' => 389,
            '+' => 584,
            ',' => 278,
            '-' => 333,
            '.' => 278,
            '/' => 278,
            '0'..='9' => 556,
            ':' | ';' => 333,
            '<' | '=' | '>' => 584,
            '?' => 611,
            '@' => 975,
            'A'..='D' => 722,
            'E' => 667,
            'F' => 611,
            'G' => 778,
            'H' => 722,
            'I' => 278,
            'J' => 556,
            'K' => 722,
            'L' => 611,
            'M' => 833,
            'N' => 722,
            'O' => 778,
            'P' => 667,
            'Q' => 778,
            'R' => 722,
            'S' => 667,
            'T' => 611,
            'U' => 722,
            'V' => 667,
            'W' => 944,
            'X' | 'Y' => 667,
            'Z' => 611,
            '[' | ']' => 333,
            '\\' => 278,
            '^' => 584,
            '_' => 556,
            '`' => 333,
            'a' => 556,
            'b' => 611,
            'c' => 556,
            'd' => 611,
            'e' => 556,
            'f' => 333,
            'g' => 611,
            'h' => 611,
            'i' | 'j' => 278,
            'k' => 556,
            'l' => 278,
            'm' => 889,
            'n'..='q' => 611,
            'r' => 389,
            's' => 556,
            't' => 333,
            'u' => 611,
            'v' => 556,
            'w' => 778,
            'x' | 'y' => 556,
            'z' => 500,
            '{' | '}' => 389,
            '|' => 280,
            '~' => 584,
            _ => 780,
        }
    } else {
        match ch {
            ' ' => 278,
            '!' => 278,
            '"' => 355,
            '#' | '$' => 556,
            '%' => 889,
            '&' => 667,
            '\'' => 191,
            '(' | ')' => 333,
            '*' => 389,
            '+' => 584,
            ',' => 278,
            '-' => 333,
            '.' => 278,
            '/' => 278,
            '0'..='9' => 556,
            ':' | ';' => 278,
            '<' | '=' | '>' => 584,
            '?' => 556,
            '@' => 1015,
            'A' | 'B' => 667,
            'C' | 'D' => 722,
            'E' => 667,
            'F' => 611,
            'G' => 778,
            'H' => 722,
            'I' => 278,
            'J' => 500,
            'K' => 667,
            'L' => 556,
            'M' => 833,
            'N' => 722,
            'O' => 778,
            'P' => 667,
            'Q' => 778,
            'R' => 722,
            'S' => 667,
            'T' => 611,
            'U' => 722,
            'V' => 667,
            'W' => 944,
            'X' | 'Y' => 667,
            'Z' => 611,
            '[' | ']' => 278,
            '\\' => 278,
            '^' => 469,
            '_' => 556,
            '`' => 333,
            'a' | 'b' => 556,
            'c' => 500,
            'd' | 'e' => 556,
            'f' => 278,
            'g' | 'h' => 556,
            'i' | 'j' => 222,
            'k' => 500,
            'l' => 222,
            'm' => 833,
            'n'..='q' => 556,
            'r' => 333,
            's' => 500,
            't' => 278,
            'u' => 556,
            'v' => 500,
            'w' => 722,
            'x'..='z' => 500,
            '{' | '}' => 334,
            '|' => 260,
            '~' => 584,
            _ => 750,
        }
    }
}

/// Conservative rendered width of `text` (points): glyph advances plus a 2 % safety margin.
fn text_width(text: &str, font: Font, size: f32) -> f32 {
    text.chars().map(|ch| font.char_width(ch)).sum::<f32>() * size * 1.02
}

/// Shorten `text` with a trailing `...` so its conservative width fits within `max_w` points
/// (empty if not even the ellipsis fits).
fn truncate_to(text: &str, font: Font, size: f32, max_w: f32) -> String {
    if max_w <= 0.0 {
        return String::new();
    }
    if text_width(text, font, size) <= max_w {
        return text.to_string();
    }
    let ell_w = text_width("...", font, size);
    if max_w <= ell_w {
        return String::new();
    }
    let mut out = String::new();
    let mut w = ell_w;
    for ch in text.chars() {
        let cw = font.char_width(ch) * size * 1.02;
        if w + cw > max_w {
            break;
        }
        out.push(ch);
        w += cw;
    }
    out.truncate(out.trim_end().len());
    out.push_str("...");
    out
}

/// Encode `text` for a PDF literal string with WinAnsiEncoding: ASCII stays as-is, Latin-1 accents
/// map to their WinAnsi byte (same code point), common typographic punctuation maps to its WinAnsi
/// byte, anything else becomes `?`; `(`, `)` and `\` are backslash-escaped.
fn encode_winansi(text: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len());
    for ch in text.chars() {
        let byte: u8 = match ch {
            ' '..='~' => ch as u8,
            '\u{2018}' => 0x91,
            '\u{2019}' => 0x92,
            '\u{201C}' => 0x93,
            '\u{201D}' => 0x94,
            '\u{2022}' => 0x95,
            '\u{2013}' => 0x96,
            '\u{2014}' => 0x97,
            '\u{2026}' => 0x85,
            '\u{00A0}'..='\u{00FF}' => ch as u8,
            '\t' | '\n' | '\r' => b' ',
            _ => b'?',
        };
        if matches!(byte, b'(' | b')' | b'\\') {
            out.push(b'\\');
        }
        out.push(byte);
    }
    out
}

/// Compact PDF number: two decimals, trailing zeros stripped, never `-0`.
fn num(v: f32) -> String {
    if !v.is_finite() {
        return "0".into();
    }
    let v = if v.abs() < 0.005 { 0.0 } else { v };
    let s = format!("{v:.2}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" {
        "0".into()
    } else {
        s.to_string()
    }
}

/// The PDF page's content stream being built.
#[derive(Default)]
struct Canvas {
    out: Vec<u8>,
}

impl Canvas {
    fn line(&mut self, s: &str) {
        self.out.extend_from_slice(s.as_bytes());
        self.out.push(b'\n');
    }

    fn fill_rgb(&mut self, c: [f32; 3]) {
        self.line(&format!("{} {} {} rg", num(c[0]), num(c[1]), num(c[2])));
    }

    fn stroke_rgb(&mut self, c: [f32; 3]) {
        self.line(&format!("{} {} {} RG", num(c[0]), num(c[1]), num(c[2])));
    }

    fn stroke_width(&mut self, w: f32) {
        self.line(&format!("{} w", num(w)));
    }

    fn move_to(&mut self, x: f32, y: f32) {
        self.line(&format!("{} {} m", num(x), num(y)));
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.line(&format!("{} {} l", num(x), num(y)));
    }

    #[allow(clippy::too_many_arguments)]
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x3: f32, y3: f32) {
        self.line(&format!("{} {} {} {} {} {} c", num(x1), num(y1), num(x2), num(y2), num(x3), num(y3)));
    }

    fn text(&mut self, font: Font, size: f32, x: f32, y: f32, rgb: [f32; 3], text: &str) {
        if text.is_empty() {
            return;
        }
        self.fill_rgb(rgb);
        self.line(&format!("BT /{} {} Tf 1 0 0 1 {} {} Tm (", font.resource(), num(size), num(x), num(y)));
        self.out.extend_from_slice(&encode_winansi(text));
        self.line(") Tj ET");
    }
}

/// Rounded rectangle path (PDF coordinates, `x`/`y` = bottom-left).
fn round_rect_path(c: &mut Canvas, x: f32, y: f32, w: f32, h: f32, r: f32) {
    let r = r.max(0.0).min(w * 0.5).min(h * 0.5);
    if r <= 0.01 {
        c.move_to(x, y);
        c.line_to(x + w, y);
        c.line_to(x + w, y + h);
        c.line_to(x, y + h);
        c.line("h");
        return;
    }
    let k = r * 0.5523;
    c.move_to(x + r, y);
    c.line_to(x + w - r, y);
    c.curve_to(x + w - r + k, y, x + w, y + r - k, x + w, y + r);
    c.line_to(x + w, y + h - r);
    c.curve_to(x + w, y + h - r + k, x + w - r + k, y + h, x + w - r, y + h);
    c.line_to(x + r, y + h);
    c.curve_to(x + r - k, y + h, x, y + h - r + k, x, y + h - r);
    c.line_to(x, y + r);
    c.curve_to(x, y + r - k, x + r - k, y, x + r, y);
    c.line("h");
}

/// Path of a header band: rounded top corners, square bottom (`y_bottom` = lower edge).
fn header_band_path(c: &mut Canvas, x: f32, y_bottom: f32, w: f32, h: f32, r: f32) {
    let r = r.max(0.0).min(w * 0.5).min(h);
    let k = r * 0.5523;
    let y_top = y_bottom + h;
    c.move_to(x, y_bottom);
    c.line_to(x, y_top - r);
    c.curve_to(x, y_top - r + k, x + r - k, y_top, x + r, y_top);
    c.line_to(x + w - r, y_top);
    c.curve_to(x + w - r + k, y_top, x + w, y_top - r + k, x + w, y_top - r);
    c.line_to(x + w, y_bottom);
    c.line("h");
}

/// Circle path (approximated by four Bézier curves).
fn circle_path(c: &mut Canvas, x: f32, y: f32, r: f32) {
    let k = r * 0.5523;
    c.move_to(x + r, y);
    c.curve_to(x + r, y + k, x + k, y + r, x, y + r);
    c.curve_to(x - k, y + r, x - r, y + k, x - r, y);
    c.curve_to(x - r, y - k, x - k, y - r, x, y - r);
    c.curve_to(x + k, y - r, x + r, y - k, x + r, y);
    c.line("h");
}

/// World (canvas) coordinates → PDF page coordinates, with the Y axis flipped (`y_pdf = page_h -
/// y_canvas`) and the whole schematic fitted and centred in the drawing area.
#[derive(Clone, Copy)]
struct Map {
    /// PDF X of `min_x`, PDF Y (top-down offset) of `min_y`.
    ox: f32,
    oy: f32,
    s: f32,
    min_x: f32,
    min_y: f32,
}

impl Map {
    fn x(&self, wx: f32) -> f32 {
        self.ox + (wx - self.min_x) * self.s
    }

    fn y(&self, wy: f32) -> f32 {
        PAGE_H - (self.oy + (wy - self.min_y) * self.s)
    }

    fn pos(&self, p: Pos2) -> (f32, f32) {
        (self.x(p.x), self.y(p.y))
    }
}

/// Fit the bounding box of `visible` into the page's drawing area, keeping the aspect ratio and
/// centring it. Coordinates stay valid for an empty/degenerate box.
fn fit_map(app: &App, visible: &[usize]) -> Map {
    let (mut min_x, mut min_y, mut max_x, mut max_y) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for &i in visible {
        let r = app.nodes[i].rect();
        min_x = min_x.min(r.min.x);
        min_y = min_y.min(r.min.y);
        max_x = max_x.max(r.max.x);
        max_y = max_y.max(r.max.y);
    }
    if !min_x.is_finite() {
        (min_x, min_y, max_x, max_y) = (0.0, 0.0, 1.0, 1.0);
    }
    // Room for pin dots on the edges and the wires' Bézier handles.
    let pad = 24.0;
    min_x -= pad;
    min_y -= pad;
    max_x += pad;
    max_y += pad;
    let bw = (max_x - min_x).max(1.0);
    let bh = (max_y - min_y).max(1.0);
    let avail_w = PAGE_W - 2.0 * MARGIN;
    let avail_h = CONTENT_TOP - CONTENT_BOTTOM;
    let s = ((avail_w / bw).min(avail_h / bh) * 0.98).clamp(0.05, 1.5);
    let ox = MARGIN + (avail_w - bw * s) * 0.5;
    let oy_top_down = (PAGE_H - CONTENT_TOP) + (avail_h - bh * s) * 0.5;
    Map { ox, oy: oy_top_down, s, min_x, min_y }
}

/// Print-friendly header colour, one per block category.
fn header_colour(n: &Node) -> [f32; 3] {
    match &n.kind {
        Kind::In { .. } => [0.16, 0.50, 0.35],
        Kind::Out { .. } => [0.16, 0.39, 0.66],
        Kind::Group => [0.42, 0.32, 0.58],
        Kind::PortIn { .. } | Kind::PortOut { .. } => [0.20, 0.44, 0.47],
        Kind::Cell(class) => {
            if sigma100::delay::is_delay(class) {
                [0.68, 0.44, 0.12]
            } else if n.eq.is_some() || n.mbeq.is_some() || n.xover.is_some() || n.fo.is_some() {
                [0.10, 0.47, 0.51]
            } else if n.native.is_some() {
                [0.45, 0.34, 0.63]
            } else {
                [0.32, 0.38, 0.52]
            }
        }
    }
}

/// Frequency in a compact readable form (`800 Hz`, `1.20 kHz`, `12.0 kHz`).
fn fmt_hz(f: f64) -> String {
    if !f.is_finite() {
        return "--".into();
    }
    if f.abs() >= 1000.0 {
        let k = f / 1000.0;
        if k.abs() >= 10.0 {
            format!("{k:.1} kHz")
        } else {
            format!("{k:.2} kHz")
        }
    } else {
        format!("{f:.0} Hz")
    }
}

/// Format a schema control value according to its kind.
fn fmt_control(kind: params::Kind, v: f64, unit: Option<&str>) -> String {
    match kind {
        params::Kind::GainDb | params::Kind::LevelDb => format!("{v:+.1} dB"),
        params::Kind::Frequency => fmt_hz(v),
        params::Kind::Q => format!("{v:.2}"),
        params::Kind::TimeMs => format!("{v:.1} ms"),
        params::Kind::DelaySamples => format!("{v:.0} smp"),
        params::Kind::DelayFrac => format!("{v:.1} %"),
        params::Kind::Percent => format!("{v:.0} %"),
        params::Kind::PhaseDeg => format!("{v:.0}\u{00B0}"),
        params::Kind::Boolean => if v != 0.0 { "on" } else { "off" }.into(),
        params::Kind::Integer | params::Kind::Index => format!("{v:.0}"),
        params::Kind::Linear => format!("{v:.2}"),
        _ => match unit {
            Some(u) => format!("{v:.2} {u}"),
            None => format!("{v:.3}"),
        },
    }
}

/// A compact parameter summary entry: short label and already-formatted value (with its unit).
fn param_summary(n: &Node) -> Vec<(String, String)> {
    let mut lines: Vec<(String, String)> = Vec::new();
    if let Some(d) = n.mbeq.as_ref().or(n.eq.as_ref()) {
        if let Some(b) = d.bands.first() {
            lines.push(("Freq".into(), fmt_hz(b.freq_hz)));
            lines.push(("Gain".into(), format!("{:+.1} dB", b.gain_db)));
            lines.push(("Q".into(), format!("{:.2}", b.q)));
            if d.bands.len() > 1 {
                lines.push(("Bands".into(), d.bands.len().to_string()));
            }
        }
        return lines;
    }
    if let Some(d) = &n.fo {
        lines.push(("Freq".into(), fmt_hz(d.freq_hz)));
        lines.push(("Gain".into(), format!("{:+.1} dB", d.gain_db)));
        return lines;
    }
    if let Some(d) = &n.xover {
        let mut freqs: Vec<f64> = d.corners().iter().map(|&(c, _)| d.corner_hz(c)).collect();
        freqs.sort_by(|a, b| a.total_cmp(b));
        freqs.dedup_by(|a, b| (*a - *b).abs() < 1.0);
        let text = freqs.iter().map(|&f| fmt_hz(f)).collect::<Vec<_>>().join(" / ");
        if !text.is_empty() {
            lines.push(("Xover".into(), text));
        }
        return lines;
    }
    match &n.native {
        Some(sigma100::native::NativeBlock::Delay(d)) => {
            let smp = d.effective_delay(0);
            if smp > 0 {
                lines.push(("Delay".into(), format!("{smp} smp ({:.1} ms)", smp as f64 * 1000.0 / FS)));
            } else {
                lines.push(("Max delay".into(), format!("{} smp", d.max_delay)));
            }
            return lines;
        }
        Some(sigma100::native::NativeBlock::Gain(g)) => {
            let mute = if g.muted { " (muted)" } else { "" };
            lines.push(("Gain".into(), format!("{:+.1} dB{mute}", g.gain_db)));
            if !g.linked && !g.channel_gains_db.is_empty() {
                lines.push((
                    "Channels".into(),
                    g.channel_gains_db.iter().map(|v| format!("{v:+.1}")).collect::<Vec<_>>().join(" / "),
                ));
            }
            return lines;
        }
        _ => {}
    }
    if let Kind::Cell(class) = &n.kind {
        if sigma100::delay::is_delay(class) {
            let longest = n.longest_delay();
            if longest > 0 {
                lines.push((
                    "Delay".into(),
                    format!("{longest} smp ({:.1} ms)", f64::from(longest) * 1000.0 / FS),
                ));
            } else {
                lines.push(("Max delay".into(), format!("{} smp", n.delay_reserve())));
            }
            return lines;
        }
    }
    if let (Some(class), Some(layout)) = (n.schema_class(), n.layout()) {
        let ctrls = params::controls(class);
        if !ctrls.is_empty() && n.controls.len() == layout.value_count() {
            for (k, c) in ctrls.iter().enumerate() {
                if lines.len() >= 4 {
                    break;
                }
                if layout.counts.get(k).copied().unwrap_or(0) == 0 {
                    continue;
                }
                let Some(&v) = n.controls.get(layout.value_index(k, 0)) else { continue };
                let name = c.label.split('(').next().unwrap_or(&c.label).trim();
                let name = if name.is_empty() { "Param" } else { name };
                lines.push((name.to_string(), fmt_control(c.kind, v, c.unit.as_deref())));
            }
        }
    }
    lines
}

/// Whether wire `w` connects two existing, visible pins of the current diagram.
fn wire_visible(app: &App, w: &Wire) -> bool {
    let (from_i, from_p) = w.from;
    let (to_i, to_p) = w.to;
    from_i < app.nodes.len()
        && to_i < app.nodes.len()
        && from_p < app.nodes[from_i].outs
        && to_p < app.nodes[to_i].ins
        && app.in_scope(from_i)
        && app.in_scope(to_i)
}

/// Draw every wire as a cubic Bézier curve from its output port to its input port.
fn draw_wires(c: &mut Canvas, app: &App, wires: &[&Wire], map: &Map) {
    c.stroke_rgb([0.44, 0.35, 0.12]);
    c.stroke_width(1.15);
    c.line("1 J 1 j");
    for w in wires {
        let a = map.pos(app.nodes[w.from.0].out_pin_pos(w.from.1));
        let b = map.pos(app.nodes[w.to.0].in_pin_pos(w.to.1));
        let off = ((b.0 - a.0).abs() * 0.5 + 8.0).clamp(14.0, 110.0);
        c.move_to(a.0, a.1);
        c.curve_to(a.0 + off, a.1, b.0 - off, b.1, b.0, b.1);
        c.line("S");
    }
}

/// Draw one block: rounded body, coloured header band, title, port dots + labels, param summary.
fn draw_block(c: &mut Canvas, n: &Node, map: &Map) {
    let size = n.size();
    let x0 = map.x(n.pos.x);
    let x1 = map.x(n.pos.x + size.x);
    let y_top = map.y(n.pos.y);
    let y_bot = map.y(n.pos.y + size.y);
    let w = (x1 - x0).max(1.0);
    let h = (y_top - y_bot).max(1.0);
    let s = map.s;
    let rad = (4.0 * s).clamp(1.5, 6.0);
    let title_size = (13.0 * s).clamp(4.5, 14.0);
    let header_h = (24.0 * s).max(title_size * 1.45).min(h * 0.55);

    // Body, then the coloured header band, then the crisp outline.
    c.fill_rgb([0.965, 0.97, 0.975]);
    round_rect_path(c, x0, y_bot, w, h, rad);
    c.line("f");
    c.fill_rgb(header_colour(n));
    header_band_path(c, x0, y_top - header_h, w, header_h, rad);
    c.line("f");
    c.stroke_rgb([0.45, 0.47, 0.52]);
    c.stroke_width(0.9);
    round_rect_path(c, x0, y_bot, w, h, rad);
    c.line("S");

    // Title in the header band (white, bold, truncated to the block width).
    let title = truncate_to(&n.title(), Font::HelveticaBold, title_size, w - 8.0);
    let ty = y_top - header_h * 0.5 - title_size * 0.35;
    c.text(Font::HelveticaBold, title_size, x0 + 4.0, ty, [1.0, 1.0, 1.0], &title);

    // Port dots and their short labels, with a clear horizontal gap between each label and the
    // pin dot it belongs to (nothing touches the output pastilles).
    let pin_size = (8.0 * s).clamp(3.5, 9.0);
    let pin_r = (1.8 * s).clamp(1.1, 2.4);
    let pin_gap = (7.0 * s).clamp(4.0, 9.0);
    let label_col = [0.22, 0.24, 0.28];
    let inner_w = (w - 2.0 * (pin_r + pin_gap)).max(0.0);
    let max_label_w = (inner_w * 0.45).max(4.0);
    let mut lowest_pin = f32::MAX;
    for k in 0..n.ins {
        let label = truncate_to(&n.pin_meta(true, k).0, Font::Courier, pin_size, max_label_w);
        let (px, py) = map.pos(n.in_pin_pos(k));
        lowest_pin = lowest_pin.min(py);
        c.fill_rgb([0.28, 0.31, 0.38]);
        circle_path(c, px, py, pin_r);
        c.line("f");
        c.text(Font::Courier, pin_size, px + pin_r + pin_gap, py - pin_size * 0.35, label_col, &label);
    }
    for k in 0..n.outs {
        let label = truncate_to(&n.pin_meta(false, k).0, Font::Courier, pin_size, max_label_w);
        let lw = text_width(&label, Font::Courier, pin_size);
        let (px, py) = map.pos(n.out_pin_pos(k));
        lowest_pin = lowest_pin.min(py);
        c.fill_rgb([0.28, 0.31, 0.38]);
        circle_path(c, px, py, pin_r);
        c.line("f");
        // Right-aligned, its right edge kept clear of the output pin dot.
        let lx = px - pin_r - pin_gap - lw;
        c.text(Font::Courier, pin_size, lx, py - pin_size * 0.35, label_col, &label);
    }

    // Parameter summary below the port rows, across the block's inner width. Each entry reads
    // `Name: value` in a slightly smaller font: the name is shortened with `...` when needed, the
    // value and its unit are never cut, and only the lines that fit above the bottom edge are drawn.
    let lines = param_summary(n);
    if lines.is_empty() {
        return;
    }
    let params_size = (7.5 * s).clamp(3.4, 8.5);
    let line_h = params_size * 1.22;
    let side_margin = (5.0 * s).clamp(3.0, 7.0);
    let region_l = x0 + side_margin;
    let max_w = (x1 - side_margin - region_l).max(0.0);
    if max_w < params_size * 6.0 {
        return;
    }
    let port_bottom = if lowest_pin.is_finite() {
        (lowest_pin - pin_size * 0.85).min(y_top - header_h - 2.0)
    } else {
        y_top - header_h - 2.0
    };
    let mut ty = port_bottom - params_size * 0.85;
    let sep = ": ";
    let sep_w = text_width(sep, Font::Helvetica, params_size);
    for (name, value) in lines {
        if ty <= y_bot + params_size * 0.8 {
            break;
        }
        let value_w = text_width(&value, Font::Helvetica, params_size);
        if value_w > max_w {
            ty -= line_h;
            continue;
        }
        let name_max = (max_w - value_w - sep_w).max(0.0);
        let name = truncate_to(&name, Font::Helvetica, params_size, name_max);
        let line = if name.is_empty() { value } else { format!("{name}{sep}{value}") };
        let lw = text_width(&line, Font::Helvetica, params_size);
        let tx = region_l + (max_w - lw).max(0.0) * 0.5;
        c.text(Font::Helvetica, params_size, tx, ty, [0.17, 0.19, 0.23], &line);
        ty -= line_h;
    }
}

/// Draw the page frame, the centred author / licence header line and the rule under it.
fn draw_frame(c: &mut Canvas) {
    c.stroke_rgb([0.22, 0.24, 0.28]);
    c.stroke_width(1.0);
    c.move_to(FRAME_MARGIN, FRAME_MARGIN);
    c.line_to(PAGE_W - FRAME_MARGIN, FRAME_MARGIN);
    c.line_to(PAGE_W - FRAME_MARGIN, PAGE_H - FRAME_MARGIN);
    c.line_to(FRAME_MARGIN, PAGE_H - FRAME_MARGIN);
    c.line("h S");
    let size = 11.5;
    let w = text_width(HEADER_TEXT, Font::HelveticaBold, size);
    c.text(Font::HelveticaBold, size, (PAGE_W - w) * 0.5, HEADER_TEXT_Y, [0.12, 0.14, 0.18], HEADER_TEXT);
    c.stroke_rgb([0.72, 0.75, 0.79]);
    c.stroke_width(0.6);
    c.move_to(FRAME_MARGIN, HEADER_RULE_Y);
    c.line_to(PAGE_W - FRAME_MARGIN, HEADER_RULE_Y);
    c.line("S");
}

/// Local date and time `(day, month, year, hour, minute)` for the cartouche. Unix builds read the
/// system clock with `localtime_r`; the browser build uses JavaScript's `Date`; other targets fall
/// back to UTC.
fn local_now() -> (u32, u32, u32, u32, u32) {
    #[cfg(all(unix, not(target_arch = "wasm32")))]
    {
        // SAFETY: `localtime_r` only writes the caller-owned `tm`; `time(null)` is always valid.
        unsafe {
            let t = libc::time(std::ptr::null_mut());
            let mut tm: libc::tm = std::mem::zeroed();
            if t != -1 && !libc::localtime_r(&t, &mut tm).is_null() {
                return (
                    tm.tm_mday as u32,
                    (tm.tm_mon + 1) as u32,
                    (tm.tm_year + 1900) as u32,
                    tm.tm_hour as u32,
                    tm.tm_min as u32,
                );
            }
        }
    }
    #[cfg(target_arch = "wasm32")]
    {
        let d = js_sys::Date::new_0();
        return (
            d.get_date() as u32,
            d.get_month() + 1,
            d.get_full_year() as u32,
            d.get_hours() as u32,
            d.get_minutes() as u32,
        );
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        utc_now()
    }
}

/// Current UTC date and time `(day, month, year, hour, minute)` from the system clock.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
fn utc_now() -> (u32, u32, u32, u32, u32) {
    let secs =
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let (y, m, d) = civil_from_days((secs / 86_400) as i64);
    let rem = secs % 86_400;
    (d, m, y, (rem / 3600) as u32, ((rem % 3600) / 60) as u32)
}

/// Civil date `(year, month, day)` from days since 1970-01-01 (Howard Hinnant's algorithm).
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
fn civil_from_days(z: i64) -> (u32, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    let y = if m <= 2 { y + 1 } else { y };
    (y as u32, m as u32, d as u32)
}

/// Remaining words of memory `k` (`0` = program PRG, `1` = parameters PAR, `2` = data DAT) as
/// `"free / max"`, or `"Dépassée"` when that memory overflowed.
fn remaining_memory(k: usize, stats: Option<MemStats>, overflow: Option<MemOverflow>) -> String {
    if overflow.is_some_and(|o| o.index() == k) {
        return "Dépassée".into();
    }
    match stats {
        Some(st) => format!("{} / {}", st.free()[k], FREE_SPACE_MAX[k]),
        None => "--".into(),
    }
}

/// Bottom title block (cartouche) attached to the page frame: two rows of four bordered cells
/// (labels above values) — file name, block and wire counts, creation date; the three remaining
/// ADAU1701 memories and the creation time.
fn draw_cartouche(
    c: &mut Canvas,
    app: &App,
    block_count: usize,
    wire_count: usize,
    stats: Option<MemStats>,
    overflow: Option<MemOverflow>,
) {
    let (day, month, year, hour, minute) = local_now();
    let date_text = format!("{day:02}/{month:02}/{year:04}");
    let time_text = format!("{hour:02}:{minute:02}");
    let file_name = app.doc_name();

    let x0 = FRAME_MARGIN;
    let x1 = PAGE_W - FRAME_MARGIN;
    let mid_y = FRAME_MARGIN + CART_H * 0.5;

    // Grid: outer top rule, mid rule and column separators (the frame closes left/right/bottom).
    c.stroke_rgb([0.22, 0.24, 0.28]);
    c.stroke_width(0.8);
    for y in [CART_TOP, mid_y] {
        c.move_to(x0, y);
        c.line_to(x1, y);
        c.line("S");
    }
    let fracs = [0.36, 0.20, 0.22, 0.22];
    let widths: Vec<f32> = fracs.iter().map(|f| (x1 - x0) * f).collect();
    let mut xs = Vec::with_capacity(4);
    let mut cursor = x0;
    for w in &widths {
        xs.push(cursor);
        cursor += w;
    }
    for &x in &xs[1..] {
        c.move_to(x, FRAME_MARGIN);
        c.line_to(x, CART_TOP);
        c.line("S");
    }

    let rows: [[(String, String); 4]; 2] = [
        [
            ("Nom du fichier".into(), file_name),
            ("Nombre de blocs".into(), block_count.to_string()),
            ("Nombre de branchements".into(), wire_count.to_string()),
            ("Date de création".into(), date_text),
        ],
        [
            ("Mémoire programme restante".into(), remaining_memory(0, stats, overflow)),
            ("Mémoire paramètres restante".into(), remaining_memory(1, stats, overflow)),
            ("Mémoire données restante".into(), remaining_memory(2, stats, overflow)),
            ("Heure de création".into(), time_text),
        ],
    ];
    let label_size = 6.0;
    let value_size = 8.5;
    let pad = 5.0;
    for (r, row) in rows.iter().enumerate() {
        let row_y = if r == 0 { mid_y } else { FRAME_MARGIN };
        let row_h = CART_H * 0.5;
        let label_y = row_y + row_h - 10.5;
        let value_y = row_y + 6.5;
        for (k, (label, value)) in row.iter().enumerate() {
            let max_w = (widths[k] - 2.0 * pad).max(0.0);
            let lx = xs[k] + pad;
            let label = truncate_to(label, Font::Helvetica, label_size, max_w);
            c.text(Font::Helvetica, label_size, lx, label_y, [0.42, 0.45, 0.50], &label);
            let value = truncate_to(value, Font::HelveticaBold, value_size, max_w);
            c.text(Font::HelveticaBold, value_size, lx, value_y, [0.12, 0.14, 0.18], &value);
        }
    }
}

/// Assemble the PDF 1.4 file: objects, exact byte-offset xref table, trailer, `%%EOF`.
fn build_pdf(title: &str, content: &[u8]) -> Vec<u8> {
    let mut objs: Vec<Vec<u8>> = Vec::new();
    objs.push(b"<< /Type /Catalog /Pages 2 0 R >>".to_vec());
    objs.push(b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec());
    objs.push(
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] \
             /Resources << /Font << /F1 4 0 R /F2 5 0 R /F3 6 0 R >> >> /Contents 7 0 R >>",
            num(PAGE_W),
            num(PAGE_H)
        )
        .into_bytes(),
    );
    objs.push(b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".to_vec());
    objs.push(b"<< /Type /Font /Subtype /Type1 /BaseFont /Courier /Encoding /WinAnsiEncoding >>".to_vec());
    objs.push(
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold /Encoding /WinAnsiEncoding >>".to_vec(),
    );
    let mut stream = Vec::new();
    stream.extend_from_slice(format!("<< /Length {} >>\nstream\n", content.len()).as_bytes());
    stream.extend_from_slice(content);
    stream.extend_from_slice(b"\nendstream");
    objs.push(stream);
    let mut info = b"<< /Producer (BOB-ADAU-DSP) /Title (".to_vec();
    info.extend_from_slice(&encode_winansi(title));
    info.extend_from_slice(b") >>");
    objs.push(info);

    let mut out = Vec::new();
    out.extend_from_slice(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n");
    let mut offsets = Vec::with_capacity(objs.len());
    for (i, body) in objs.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
        out.extend_from_slice(body);
        out.extend_from_slice(b"\nendobj\n");
    }
    let xref_at = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n", objs.len() + 1).as_bytes());
    out.extend_from_slice(b"0000000000 65535 f \n");
    for off in &offsets {
        out.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R /Info 8 0 R >>\nstartxref\n{xref_at}\n%%EOF\n",
            objs.len() + 1
        )
        .as_bytes(),
    );
    out
}

/// Render the current schematic (the diagram shown on the canvas) to PDF bytes. `stats` / `overflow`
/// are the Free Space indicator's figures when available; they only feed the footer cartouche.
pub(crate) fn pdf_bytes(app: &App, stats: Option<MemStats>, overflow: Option<MemOverflow>) -> Vec<u8> {
    let visible: Vec<usize> = (0..app.nodes.len()).filter(|&i| app.in_scope(i)).collect();
    let wires: Vec<&Wire> = app.wires.iter().filter(|w| wire_visible(app, w)).collect();
    let mut c = Canvas::default();
    // Printable white page background, then the page frame and author / licence header.
    c.fill_rgb([1.0, 1.0, 1.0]);
    c.line(&format!("0 0 {} {} re f", num(PAGE_W), num(PAGE_H)));
    draw_frame(&mut c);
    if visible.is_empty() {
        let size = 14.0;
        let msg = "Empty schematic";
        let x = (PAGE_W - text_width(msg, Font::Helvetica, size)) * 0.5;
        c.text(Font::Helvetica, size, x, PAGE_H * 0.5, [0.45, 0.47, 0.5], msg);
    } else {
        let map = fit_map(app, &visible);
        draw_wires(&mut c, app, &wires, &map);
        for &i in &visible {
            draw_block(&mut c, &app.nodes[i], &map);
        }
    }
    draw_cartouche(&mut c, app, visible.len(), wires.len(), stats, overflow);
    let title = format!("{} - BOB-ADAU-DSP schematic", app.doc_name());
    build_pdf(&title, &c.out)
}

/// Write the schematic's PDF to `path`; returns the number of bytes written.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn export_pdf_to(app: &App, path: &std::path::Path) -> Result<usize, String> {
    let bytes = pdf_bytes(app, app.memory.stats(), app.memory.overflow());
    crate::project::write_atomic(path, &bytes).map_err(|e| e.to_string())?;
    Ok(bytes.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_app(tag: &str) -> (App, std::path::PathBuf) {
        let cfg = std::env::temp_dir().join(format!("adau-editor-test-pdf-{tag}-{}", std::process::id()));
        std::env::set_var("XDG_CONFIG_HOME", &cfg);
        (App::new(), cfg)
    }

    fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
        hay.windows(needle.len()).position(|w| w == needle)
    }

    fn rfind(hay: &[u8], needle: &[u8]) -> Option<usize> {
        hay.windows(needle.len()).rposition(|w| w == needle)
    }

    /// Validate the page structure: header, `startxref` → `xref`, every in-use xref offset pointing
    /// at its `N 0 obj`, trailer and `%%EOF`, and the A4 landscape page box.
    fn check_pdf(bytes: &[u8]) {
        assert!(bytes.starts_with(b"%PDF-1.4"), "PDF header");
        assert!(bytes.ends_with(b"%%EOF\n"), "PDF trailer end");
        let start = rfind(bytes, b"startxref").expect("startxref");
        let tail = std::str::from_utf8(&bytes[start + b"startxref".len()..]).expect("ascii tail");
        let offset: usize = tail.split_whitespace().next().expect("offset").parse().expect("number");
        assert!(bytes[offset..].starts_with(b"xref\n"), "startxref points at the xref table");
        let trailer = find(&bytes[offset..], b"trailer").expect("trailer") + offset;
        let table = std::str::from_utf8(&bytes[offset..trailer]).expect("ascii xref");
        let lines: Vec<&str> = table.lines().collect();
        assert_eq!(lines[0], "xref");
        let header: Vec<&str> = lines[1].split_whitespace().collect();
        assert_eq!(header[0], "0");
        let count: usize = header[1].parse().unwrap();
        let entries = &lines[2..];
        assert_eq!(entries.len(), count, "xref entry count");
        assert_eq!(entries[0], "0000000000 65535 f ");
        for (i, entry) in entries[1..].iter().enumerate() {
            assert_eq!(entry.len(), 19, "xref entry width: {entry:?}");
            assert!(entry.ends_with(" 00000 n "), "in-use entry: {entry:?}");
            let off: usize = entry[..10].parse().expect("offset");
            let expect = format!("{} 0 obj\n", i + 1);
            assert!(
                bytes[off..].starts_with(expect.as_bytes()),
                "object {} offset {off} points at {:?}",
                i + 1,
                String::from_utf8_lossy(&bytes[off..off + 12.min(bytes.len() - off)])
            );
        }
        assert!(find(bytes, b"/MediaBox [0 0 841.89 595.28]").is_some(), "A4 landscape");
        assert!(find(&bytes[trailer..], b"/Root 1 0 R").is_some(), "trailer root");
    }

    #[test]
    fn minimal_schematic_generates_a_valid_vector_pdf() {
        let (mut app, cfg) = test_app("valid");

        // An empty schematic still produces a well-formed page (no panic, placeholder text).
        let empty = pdf_bytes(&app, None, None);
        check_pdf(&empty);
        assert!(find(&empty, b"Empty schematic").is_some());
        // Page frame (14 pt inset) + top author/licence line (WinAnsi byte for 'é') + cartouche labels.
        assert!(
            find(&empty, b"14 14 m\n827.89 14 l\n827.89 581.28 l\n14 581.28 l\nh S\n").is_some(),
            "frame"
        );
        assert!(
            find(&empty, b"BOB ADAU DSP : cr\xE9e par DERO DIDIER , licence MIT").is_some(),
            "header line"
        );
        assert!(find(&empty, b"Nom du fichier").is_some());
        assert!(find(&empty, b"Nombre de blocs").is_some());
        assert!(find(&empty, b"Nombre de branchements").is_some());
        assert!(find(&empty, b"Date de cr\xE9ation").is_some());
        assert!(find(&empty, b"Heure de cr\xE9ation").is_some());
        assert!(find(&empty, b"M\xE9moire programme restante").is_some());
        assert!(find(&empty, b"M\xE9moire param\xE8tres restante").is_some());
        assert!(find(&empty, b"M\xE9moire donn\xE9es restante").is_some());
        assert!(find(&empty, b"Untitled").is_some(), "default file name in the cartouche");

        // Minimal In -> EQ -> Out schematic.
        app.add_node_at(Kind::In { mode: InMode::I2s }, Pos2::new(40.0, 60.0));
        let i = app.nodes.len() - 1;
        app.add_node_at(Kind::Cell("EQ1940Single".into()), Pos2::new(240.0, 60.0));
        let e = app.nodes.len() - 1;
        app.add_node_at(Kind::Out { digout: 8 }, Pos2::new(460.0, 60.0));
        let o = app.nodes.len() - 1;
        app.wires.push(Wire { from: (i, 0), to: (e, 0), elbow: false, bend: None, route: Vec::new() });
        app.wires.push(Wire { from: (e, 0), to: (o, 0), elbow: false, bend: None, route: Vec::new() });
        // Parentheses, a backslash and an accent in a block title exercise the WinAnsi escaping.
        app.nodes[e].label = "EQ (test) \\ caf\u{00E9}".into();
        let stats = MemStats { used: [40, 14, 8] };
        let bytes = pdf_bytes(&app, Some(stats), None);
        check_pdf(&bytes);

        // Counts and remaining memories fill the cartouche cells.
        assert!(find(&bytes, b"984 / 1024").is_some(), "PRG remaining");
        assert!(find(&bytes, b"1010 / 1024").is_some(), "PAR remaining");
        assert!(find(&bytes, b"2040 / 2048").is_some(), "DAT remaining");
        // Escaped literal string: parens, backslash and the WinAnsi byte for 'é'.
        assert!(find(&bytes, b"EQ \\(test\\) \\\\ caf\xE9").is_some());
        // Vector drawing: Bézier wire curves, filled header bands and text.
        let stream_at = find(&bytes, b"stream\n").expect("content stream") + b"stream\n".len();
        let stream_end = find(&bytes[stream_at..], b"\nendstream").expect("endstream") + stream_at;
        let content = &bytes[stream_at..stream_end];
        assert!(find(content, b" c\n").is_some(), "wire curves are cubic Béziers");
        assert!(find(content, b" c\nS\n").is_some(), "wires are stroked curves");
        assert!(find(content, b" Tj ET\n").is_some(), "block titles / params use text");
        assert!(find(content, b"0 0 841.89 595.28 re f\n").is_some(), "white page background");

        // Overflowing resources read « Dépassée » in the cartouche.
        let over = pdf_bytes(&app, Some(stats), Some(MemOverflow::Data));
        check_pdf(&over);
        assert!(find(&over, b"D\xE9pass\xE9e").is_some());
        assert!(find(&over, b"2040 / 2048").is_none(), "overflowing DAT hides its word count");

        // Pure date conversion used by the UTC fallback.
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(11_017), (2000, 3, 1));
        assert_eq!(civil_from_days(19_782), (2024, 2, 29));
        assert_eq!(civil_from_days(20_816), (2026, 12, 29));

        let _ = std::fs::remove_dir_all(cfg);
    }
}
