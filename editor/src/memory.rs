//! The editor's live **Free Space** indicator: Program RAM, Parameter RAM and Data RAM words left
//! on the ADAU1701 for the schematic as it currently stands.
//!
//! The figures come from a silent, local compile (`App::compile_program`), never from the device
//! state: the last download, the status bar and the USBi/meters are left alone. A structural
//! signature of the schematic detects the edits that can change memory sizes (blocks added or
//! removed, params, tables, delay reserves, wiring, compiler options) and ignores everything purely
//! visual (positions, wire bends, pan/zoom), so dragging a block never recompiles; a real edit is
//! debounced by [`FREE_SPACE_DEBOUNCE`] before the compile runs.

use super::*;
use eframe::egui::text::{LayoutJob, TextFormat};
use std::hash::{Hash, Hasher};
use std::time::Duration;
use web_time::Instant;

/// Capacity of each ADAU1701 memory, in the order the indicator prints them: program words,
/// parameter RAM (coeff) words, data RAM words.
pub(crate) const FREE_SPACE_MAX: [usize; 3] = [
    sigma100::asm::PROGRAM_SIZE,
    sigma100::asm::PARAM_RAM_SIZE as usize,
    sigma100::asm::DATA_RAM_SIZE as usize,
];

/// Settling time before a schematic edit triggers the silent recompile of the indicator.
pub(crate) const FREE_SPACE_DEBOUNCE: Duration = Duration::from_millis(150);

/// Short resource tags printed in the compact indicator, in [`FREE_SPACE_MAX`] order.
const RES_LABELS: [&str; 3] = ["PRG", "PAR", "DAT"];
/// Full resource names for the tooltip, in [`FREE_SPACE_MAX`] order.
const RES_TITLES: [&str; 3] = ["Program RAM", "Parameter RAM", "Data RAM"];

/// Memory figures of one successful compile: words used in each resource.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct MemStats {
    /// Used words: `[program, parameter RAM, data RAM]`.
    pub(crate) used: [usize; 3],
}

impl MemStats {
    /// Read the three counters off a compiled program (read-only: `CompiledProgram` is untouched).
    pub(crate) fn from_program(p: &compile::CompiledProgram) -> Self {
        MemStats { used: [p.program_used() as usize, p.param_used() as usize, p.data_used as usize] }
    }

    /// Words left in each resource, saturating at zero (`free = max - used`).
    pub(crate) fn free(&self) -> [usize; 3] {
        std::array::from_fn(|k| FREE_SPACE_MAX[k].saturating_sub(self.used[k]))
    }
}

/// Which resource a compile failed to fit in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MemOverflow {
    Program,
    Param,
    Data,
}

impl MemOverflow {
    /// Index into [`FREE_SPACE_MAX`] / [`MemStats::used`].
    pub(crate) fn index(self) -> usize {
        match self {
            MemOverflow::Program => 0,
            MemOverflow::Param => 1,
            MemOverflow::Data => 2,
        }
    }
}

/// Classify a compile error as a memory overflow when it is one (the compiler and assembler
/// messages in `engine/src/compile.rs` / `engine/src/asm.rs`), so the indicator can show that
/// resource in red instead of treating it as a wiring error.
pub(crate) fn overflow_of(error: &str) -> Option<MemOverflow> {
    if error.contains("instructions; the ADAU1701 runs at most")
        || error.contains("the program needs") && error.contains("instructions")
    {
        Some(MemOverflow::Program)
    } else if error.contains("words of parameter RAM") || error.contains("coeff address overflow") {
        Some(MemOverflow::Param)
    } else if error.contains("words of data RAM") || error.contains("data address overflow") {
        Some(MemOverflow::Data)
    } else {
        None
    }
}

/// How much headroom a resource has left, for its colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FreeLevel {
    /// More than 25 % free.
    Plenty,
    /// 10 % to 25 % free (inclusive).
    Tight,
    /// Less than 10 % free, or overflow.
    Low,
}

/// Headroom of `free` words out of `max`: > 25 % plenty, 10 %..=25 % tight, < 10 % low.
pub(crate) fn free_level(free: usize, max: usize) -> FreeLevel {
    if free * 100 > max * 25 {
        FreeLevel::Plenty
    } else if free * 10 >= max {
        FreeLevel::Tight
    } else {
        FreeLevel::Low
    }
}

/// Colour of a resource at `level` (green / orange / red), readable on both themes.
fn level_colour(level: FreeLevel, dark: bool) -> Color32 {
    match (level, dark) {
        (FreeLevel::Plenty, true) => Color32::from_rgb(120, 220, 140),
        (FreeLevel::Plenty, false) => Color32::from_rgb(20, 120, 50),
        (FreeLevel::Tight, true) => Color32::from_rgb(235, 165, 70),
        (FreeLevel::Tight, false) => Color32::from_rgb(170, 95, 0),
        (FreeLevel::Low, true) => Color32::from_rgb(240, 90, 80),
        (FreeLevel::Low, false) => Color32::from_rgb(190, 40, 35),
    }
}

fn neutral_colour(dark: bool) -> Color32 {
    if dark {
        Color32::from_gray(160)
    } else {
        Color32::from_gray(90)
    }
}

/// State of the live Free Space indicator (see the module docs).
#[derive(Default)]
pub(crate) struct MemoryWatch {
    /// Signature the figures were last computed for.
    applied: Option<u64>,
    /// A newer signature noticed at the given instant, waiting out the debounce.
    pending: Option<(u64, Instant)>,
    /// Figures of the last successful compile.
    stats: Option<MemStats>,
    /// The resource that overflowed, when the latest compile failed with a memory overflow.
    overflow: Option<MemOverflow>,
    /// The latest compile error when it wasn't an overflow (wiring still in progress, …).
    error: Option<String>,
}

impl MemoryWatch {
    /// The last successful memory figures, if any (read-only view for the PDF cartouche).
    pub(crate) fn stats(&self) -> Option<MemStats> {
        self.stats
    }

    /// The resource that overflowed in the latest compile attempt, if any.
    pub(crate) fn overflow(&self) -> Option<MemOverflow> {
        self.overflow
    }
}

/// Hash one node's compile-relevant state: kind, container placement, pins, params, controls,
/// tables and the designs/settings the compiler reads directly. Purely visual fields (position,
/// width, custom canvas size, port label caches) are deliberately left out.
fn hash_node(n: &Node, h: &mut impl Hasher) {
    n.id.hash(h);
    match &n.kind {
        Kind::In { mode } => {
            0u8.hash(h);
            matches!(mode, InMode::Tdm).hash(h);
        }
        Kind::Out { digout } => {
            1u8.hash(h);
            digout.hash(h);
        }
        Kind::Cell(class) => {
            2u8.hash(h);
            class.hash(h);
        }
        Kind::Group => 3u8.hash(h),
        Kind::PortIn { slot } => {
            4u8.hash(h);
            slot.hash(h);
        }
        Kind::PortOut { slot } => {
            5u8.hash(h);
            slot.hash(h);
        }
    }
    n.parent.hash(h);
    n.case.hash(h);
    n.ins.hash(h);
    n.outs.hash(h);
    n.repeat.hash(h);
    n.max_delay.hash(h);
    n.label.hash(h);
    n.input_labels.hash(h);
    n.params.len().hash(h);
    for v in &n.params {
        v.to_bits().hash(h);
    }
    n.controls.len().hash(h);
    for v in &n.controls {
        v.to_bits().hash(h);
    }
    n.tables.len().hash(h);
    for t in &n.tables {
        t.len().hash(h);
        for v in t {
            v.to_bits().hash(h);
        }
    }
    // Designs / settings the compiler reads directly rather than through `params`: the synthetic
    // multi-band EQ, crossovers, native blocks, switch and multiplexer selectors, compressor curves.
    format!("{:?}", n.mbeq).hash(h);
    format!("{:?}", n.xover).hash(h);
    format!("{:?}", n.curve).hash(h);
    format!("{:?}", n.gcurve).hash(h);
    format!("{:?}", n.switch).hash(h);
    format!("{:?}", n.selector).hash(h);
    format!("{:?}", n.native).hash(h);
}

impl App {
    /// Structural signature of the current schematic for the Free Space indicator: everything the
    /// compile's memory sizes depend on (compiler options, nodes and settings, wiring endpoints)
    /// and nothing purely visual (positions, wire bends/routes, selection, pan/zoom).
    pub(crate) fn memory_sig(&self) -> u64 {
        use std::collections::hash_map::DefaultHasher;
        let mut h = DefaultHasher::new();
        matches!(self.compiler, CompilerMode::Optimised).hash(&mut h);
        self.elide_nops.hash(&mut h);
        self.nodes.len().hash(&mut h);
        for n in &self.nodes {
            hash_node(n, &mut h);
        }
        self.wires.len().hash(&mut h);
        for w in &self.wires {
            w.from.hash(&mut h);
            w.to.hash(&mut h);
        }
        h.finish()
    }

    /// Debounced silent recompile for the Free Space indicator. Compiles locally through
    /// [`App::compile_program`] only — the last download (`App::last`), the status bar and the
    /// device/USBi state are never touched. While dragging a block or panning, the signature does
    /// not change, so nothing runs; a real edit compiles once [`FREE_SPACE_DEBOUNCE`] after the
    /// last change.
    pub(crate) fn memory_tick(&mut self, ctx: &egui::Context) {
        let sig = self.memory_sig();
        let applied = self.memory.applied;
        if applied == Some(sig) {
            self.memory.pending = None;
            return;
        }
        let now = Instant::now();
        match self.memory.pending {
            Some((psig, t0)) if psig == sig => {
                let wait = FREE_SPACE_DEBOUNCE.saturating_sub(t0.elapsed());
                if !wait.is_zero() {
                    ctx.request_repaint_after(wait);
                    return;
                }
            }
            _ => {
                // The first calculation (empty canvas, or just after New) is immediate; later
                // edits wait out the debounce so a drag or slider sweep doesn't compile every frame.
                if applied.is_some() {
                    self.memory.pending = Some((sig, now));
                    ctx.request_repaint_after(FREE_SPACE_DEBOUNCE);
                    return;
                }
            }
        }
        self.memory.applied = Some(sig);
        self.memory.pending = None;
        match self.compile_program() {
            Ok(p) => {
                self.memory.stats = Some(MemStats::from_program(&p));
                self.memory.overflow = None;
                self.memory.error = None;
            }
            // Keep the last valid figures (if any): an overflow is remembered so its resource
            // shows in red, and any other error (wiring in progress, …) is explained in the tooltip.
            Err(e) => {
                self.memory.overflow = overflow_of(&e);
                self.memory.error = Some(e);
            }
        }
    }
}

fn push_segment(job: &mut LayoutJob, font: &egui::FontId, text: &str, color: Color32) {
    job.append(text, 0.0, TextFormat { font_id: font.clone(), color, ..Default::default() });
}

/// The compact indicator: `Free Space  PRG: 984/1024  PAR: 1010/1024  DAT: 2040/2048`, in
/// monospace, each resource coloured by its headroom (values are **free** words over the total).
/// Hovering shows the `Used / Free / Max` breakdown and any current compile error / overflow.
pub(crate) fn free_space_widget(watch: &MemoryWatch, ui: &mut egui::Ui) {
    let dark = ui.visuals().dark_mode;
    let neutral = neutral_colour(dark);
    let font = egui::FontId::monospace(12.0);
    let mut job = LayoutJob::default();
    push_segment(&mut job, &font, "Free Space", neutral);
    let free = watch.stats.map(|s| s.free());
    for (k, &max) in FREE_SPACE_MAX.iter().enumerate() {
        push_segment(&mut job, &font, "  ", neutral);
        let overflow = watch.overflow.map(MemOverflow::index) == Some(k);
        let (text, color) = if overflow {
            (format!("{}: OVER", RES_LABELS[k]), level_colour(FreeLevel::Low, dark))
        } else if let Some(f) = free {
            let c = level_colour(free_level(f[k], max), dark);
            (format!("{}: {}/{}", RES_LABELS[k], f[k], max), c)
        } else {
            (format!("{}: --/{}", RES_LABELS[k], max), neutral)
        };
        push_segment(&mut job, &font, &text, color);
    }
    let tip = free_space_tooltip(watch);
    ui.add(egui::Label::new(job)).on_hover_text(tip);
}

/// Tooltip body: one `Used / Free / Max` line per resource plus the current compile error, if any.
fn free_space_tooltip(watch: &MemoryWatch) -> String {
    let mut s = String::new();
    for (k, &title) in RES_TITLES.iter().enumerate() {
        let max = FREE_SPACE_MAX[k];
        let over = watch.overflow.map(MemOverflow::index) == Some(k);
        match watch.stats {
            Some(st) => {
                let used = st.used[k];
                let free = st.free()[k];
                let pct = 100.0 * free as f64 / max as f64;
                s.push_str(&format!("{title}: Used {used} / Free {free} / Max {max} ({pct:.1}% free)"));
            }
            None => s.push_str(&format!("{title}: Used -- / Free -- / Max {max}")),
        }
        if over {
            s.push_str("  [OVERFLOW]");
        }
        s.push('\n');
    }
    if let Some(e) = &watch.error {
        s.push('\n');
        if watch.overflow.is_some() {
            s.push_str(&format!("Overflow: {e}\n"));
        }
        if watch.overflow.is_none() {
            if watch.stats.is_some() {
                s.push_str("The schematic doesn't compile right now; showing the last valid calculation.\n");
            }
            s.push_str(&format!("Compile error: {e}"));
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::Pos2;

    fn test_app(tag: &str) -> (App, std::path::PathBuf) {
        let cfg = std::env::temp_dir().join(format!("adau-editor-test-mem-{tag}-{}", std::process::id()));
        std::env::set_var("XDG_CONFIG_HOME", &cfg);
        (App::new(), cfg)
    }

    fn wire(app: &mut App, from: PinAddr, to: PinAddr) {
        app.wires.push(Wire { from, to, elbow: false, bend: None, route: Vec::new() });
    }

    /// In → Out straight through; returns `(in index, out index)`.
    fn in_out(app: &mut App) -> (usize, usize) {
        app.add_node_at(Kind::In { mode: InMode::I2s }, Pos2::new(0.0, 0.0));
        let i = app.nodes.len() - 1;
        app.add_node_at(Kind::Out { digout: 8 }, Pos2::new(400.0, 0.0));
        let o = app.nodes.len() - 1;
        wire(app, (i, 0), (o, 0));
        (i, o)
    }

    fn assert_free_shrinks(label: &str, before: MemStats, after: MemStats) {
        for (k, &max) in FREE_SPACE_MAX.iter().enumerate() {
            assert_eq!(before.used[k] + before.free()[k], max, "{label}: free = max - used before {k}");
            assert_eq!(after.used[k] + after.free()[k], max, "{label}: free = max - used after {k}");
            assert!(
                after.free()[k] < before.free()[k],
                "{label}: free {k} should shrink ({} -> {}, used {} -> {})",
                before.free()[k],
                after.free()[k],
                before.used[k],
                after.used[k],
            );
        }
    }

    #[test]
    fn free_space_shrinks_when_a_block_is_added() {
        let (mut app, cfg) = test_app("shrink");
        let (i, o) = in_out(&mut app);
        let before = MemStats::from_program(&app.compile_program().expect("In → Out compiles"));

        // A delay in the chain: In → Delay → Out (its delay line eats data RAM, its cell takes
        // program words and coeffs).
        app.add_node_at(Kind::Cell("MultCtrlDelGrowAlg".into()), Pos2::new(200.0, 0.0));
        let d = app.nodes.len() - 1;
        app.nodes[d].max_delay = Some(512);
        app.wires.clear();
        wire(&mut app, (i, 0), (d, 0));
        wire(&mut app, (d, 0), (o, 0));
        let with_delay = MemStats::from_program(&app.compile_program().expect("delay compiles"));
        assert_free_shrinks("delay", before, with_delay);

        // An EQ in the chain: In → EQ → Out.
        app.reset_document();
        let (i, o) = in_out(&mut app);
        app.add_node_at(Kind::Cell("EQ1940Single".into()), Pos2::new(200.0, 0.0));
        let e = app.nodes.len() - 1;
        app.wires.clear();
        wire(&mut app, (i, 0), (e, 0));
        wire(&mut app, (e, 0), (o, 0));
        let with_eq = MemStats::from_program(&app.compile_program().expect("EQ compiles"));
        assert_free_shrinks("EQ", before, with_eq);

        let _ = std::fs::remove_dir_all(cfg);
    }

    #[test]
    fn memory_sig_ignores_positions_and_tracks_wiring_and_params() {
        let (mut app, cfg) = test_app("sig");
        let (i, o) = in_out(&mut app);
        let base = app.memory_sig();
        // Moving a block / panning is visual only: no recompile.
        app.nodes[i].pos = Pos2::new(123.0, 456.0);
        app.nodes[o].pos = Pos2::new(789.0, 12.0);
        assert_eq!(app.memory_sig(), base);
        // Rewiring changes what is built.
        app.wires.clear();
        wire(&mut app, (o, 0), (i, 0));
        assert_ne!(app.memory_sig(), base);
        // Adding a block changes the sizes.
        let with_wire = app.memory_sig();
        app.add_node_at(Kind::Cell("EQ1940Single".into()), Pos2::new(200.0, 0.0));
        assert_ne!(app.memory_sig(), with_wire);
        // A param edit that affects memory (a delay reserve) changes the signature too.
        let (mut delay_app, cfg2) = test_app("sig_delay");
        let (i, o) = in_out(&mut delay_app);
        delay_app.add_node_at(Kind::Cell("MultCtrlDelGrowAlg".into()), Pos2::new(200.0, 0.0));
        let d = delay_app.nodes.len() - 1;
        delay_app.wires.clear();
        wire(&mut delay_app, (i, 0), (d, 0));
        wire(&mut delay_app, (d, 0), (o, 0));
        let s0 = delay_app.memory_sig();
        delay_app.nodes[d].max_delay = Some(1000);
        assert_ne!(delay_app.memory_sig(), s0);
        let _ = std::fs::remove_dir_all(cfg);
        let _ = std::fs::remove_dir_all(cfg2);
    }

    #[test]
    fn free_level_thresholds_and_overflow_classification() {
        assert_eq!(free_level(1024, 1024), FreeLevel::Plenty);
        assert_eq!(free_level(257, 1024), FreeLevel::Plenty); // just over 25 %
        assert_eq!(free_level(256, 1024), FreeLevel::Tight); // exactly 25 %
        assert_eq!(free_level(103, 1024), FreeLevel::Tight); // just over 10 %
        assert_eq!(free_level(102, 1024), FreeLevel::Low); // just under 10 %
        assert_eq!(free_level(0, 1024), FreeLevel::Low);

        assert_eq!(
            overflow_of("the program needs 1050 instructions; the ADAU1701 runs at most 1016 per sample"),
            Some(MemOverflow::Program)
        );
        assert_eq!(
            overflow_of("the design needs 1200 words of parameter RAM; the ADAU1701 has 1024"),
            Some(MemOverflow::Param)
        );
        assert_eq!(
            overflow_of("the design needs 3000 words of data RAM; the ADAU1701 has 2048 words of data RAM"),
            Some(MemOverflow::Data)
        );
        assert_eq!(overflow_of("two wires drive input 1 of Mixer"), None);
    }
}
