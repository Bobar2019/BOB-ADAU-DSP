//! French tooltip layer for the toolbox cells and the Properties panel (Help ▸ "Show French
//! tooltips").
//!
//! The texts live in `fr.txt`, a hand-maintained plain-text table keyed by catalog class name,
//! `native:<preset label>`, `family:<id>` or a `prop:` key (`prop:<label>` shared glossary,
//! `prop:<class>:<label>` per-class override, `prop:attr:<name>` family attribute,
//! `prop:ui:<label>` editor UI label); it is embedded in the binary at build time.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;

/// `key -> text` map parsed once from `fr.txt`.
fn map() -> &'static HashMap<String, String> {
    static MAP: OnceLock<HashMap<String, String>> = OnceLock::new();
    MAP.get_or_init(|| parse_table(include_str!("fr.txt")).into_iter().collect())
}

/// Parse the plain-text table: `[key]` opens an entry, the following lines (joined with `\n`) are
/// its text; lines starting with `#` are comments, blank lines around entries are ignored.
fn parse_table(src: &'static str) -> Vec<(String, String)> {
    fn flush(out: &mut Vec<(String, String)>, key: &mut Option<&str>, lines: &mut Vec<&str>) {
        if let Some(k) = key.take() {
            let body = lines.join("\n");
            let body = body.trim_matches('\n');
            if !body.is_empty() {
                out.push((k.to_owned(), body.to_owned()));
            }
        }
        lines.clear();
    }
    let mut out = Vec::new();
    let mut key: Option<&str> = None;
    let mut lines: Vec<&str> = Vec::new();
    for raw in src.lines() {
        let line = raw.trim_end();
        if line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') && line.len() > 2 {
            flush(&mut out, &mut key, &mut lines);
            key = Some(&line[1..line.len() - 1]);
        } else if key.is_some() {
            lines.push(line);
        }
    }
    flush(&mut out, &mut key, &mut lines);
    out
}

/// The French description stored under `key` (class name, `native:<label>`, `family:<id>` or a
/// `prop:` text), if written.
pub fn fr_for(key: &str) -> Option<&'static str> {
    map().get(key).map(|text| text.as_str())
}

/// A numbered Properties label with its digits collapsed to `N` (`Gain 2` → `Gain N`,
/// `Band 3 Frequency` → `Band N Frequency`), so one glossary entry covers a whole repeated family.
/// Crossover mid bands named `Mid A`, `Mid B`… map to `Mid N` too.
fn normalize_index(label: &str) -> String {
    let mut out = String::with_capacity(label.len());
    let mut in_digits = false;
    for ch in label.chars() {
        if ch.is_ascii_digit() {
            if !in_digits {
                out.push('N');
                in_digits = true;
            }
        } else {
            in_digits = false;
            out.push(ch);
        }
    }
    let words: Vec<&str> = out.split(' ').collect();
    let mut norm = String::with_capacity(out.len());
    for (k, w) in words.iter().enumerate() {
        if k > 0 {
            norm.push(' ');
        }
        let b = w.as_bytes();
        if k > 0 && words[k - 1] == "Mid" && b.len() == 1 && b[0].is_ascii_uppercase() {
            norm.push('N');
        } else {
            norm.push_str(w);
        }
    }
    norm
}

/// The shared glossary entry of a Properties label (`prop:<label>`, then its normalised form).
fn fr_glossary(label: &str) -> Option<&'static str> {
    fr_for(&format!("prop:{label}")).or_else(|| fr_for(&format!("prop:{}", normalize_index(label))))
}

/// The French explanation of a Properties label: a class-specific text
/// (`prop:<class>:<label>`) first, then the shared glossary (`prop:<label>`).
/// `class` is the catalog class or the native block class (e.g. `Native.Crossover`).
pub(crate) fn fr_prop(class: &str, label: &str) -> Option<&'static str> {
    fr_for(&format!("prop:{class}:{label}"))
        .or_else(|| fr_for(&format!("prop:{class}:{}", normalize_index(label))))
        .or_else(|| fr_glossary(label))
}

/// The French explanation of a native block's control label (a slider): a control-specific
/// override (`prop:ctl:<class>:<label>`) first — for the rare label that names both a setting and
/// a control (e.g. `Smoothing`) — then [`fr_prop`].
pub(crate) fn fr_ctl(class: &str, label: &str) -> Option<&'static str> {
    fr_for(&format!("prop:ctl:{class}:{label}"))
        .or_else(|| fr_for(&format!("prop:ctl:{class}:{}", normalize_index(label))))
        .or_else(|| fr_prop(class, label))
}

/// The French explanation of a family variant attribute (`prop:attr:<name>`, no glossary
/// fallback: attribute names like `Type` or `Hold` mean something else on block settings).
pub(crate) fn fr_prop_attr(name: &str) -> Option<&'static str> {
    fr_for(&format!("prop:attr:{name}"))
}

/// The French explanation of a Properties editor UI label (`prop:ui:<label>`, numbered labels
/// normalised to `N`). With no glossary fallback: a UI word like `Gain` or `Hold` has its own
/// meaning in the editor it labels.
pub(crate) fn fr_ui(label: &str) -> Option<&'static str> {
    fr_for(&format!("prop:ui:{label}")).or_else(|| fr_for(&format!("prop:ui:{}", normalize_index(label))))
}

/// Hover on `resp`: the shared French text of `class`'s Properties label `label`.
pub(crate) fn hover_prop(resp: egui::Response, class: &str, label: &str) -> egui::Response {
    hover_with_fr(resp, None, fr_prop(class, label))
}

/// Hover on `resp`: the English text `en` if any, then the French text of `class`'s label.
pub(crate) fn hover_prop_en(
    resp: egui::Response,
    class: &str,
    label: &str,
    en: Option<&str>,
) -> egui::Response {
    hover_with_fr(resp, en, fr_prop(class, label))
}

/// Hover on `resp`: the French text of family variant attribute `name`.
pub(crate) fn hover_prop_attr(resp: egui::Response, name: &str) -> egui::Response {
    hover_with_fr(resp, None, fr_prop_attr(name))
}

/// Hover on `resp`: the French text stored under `prop:ui:<label>`.
pub(crate) fn hover_ui(resp: egui::Response, label: &str) -> egui::Response {
    hover_with_fr(resp, None, fr_ui(label))
}

/// Hover on `resp`: the English text `en` if any, then the French text of UI label `label`.
pub(crate) fn hover_ui_en(resp: egui::Response, label: &str, en: Option<&str>) -> egui::Response {
    hover_with_fr(resp, en, fr_ui(label))
}

/// The English-only text `en` with the French layer appended under `---` when enabled, for
/// `on_disabled_hover_text` (which only shows while the widget is disabled).
pub(crate) fn with_fr_enabled(en: &str, fr: Option<&str>) -> String {
    match (is_enabled(), fr.filter(|s| !s.is_empty())) {
        (true, Some(fr)) => format!("{en}\n\n---\n\n{fr}"),
        _ => en.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_parses_sections_and_comments() {
        let src = "# comment\n[AbsAlg]\nRôle : a.\nEntrées : b.\n\n[family:xover]\nRôle : c.\n";
        let t = parse_table(src);
        assert_eq!(t.len(), 2);
        assert_eq!(t[0], ("AbsAlg".to_owned(), "Rôle : a.\nEntrées : b.".to_owned()));
        assert_eq!(t[1], ("family:xover".to_owned(), "Rôle : c.".to_owned()));
    }

    #[test]
    fn fr_table_has_unique_non_empty_entries() {
        let t = parse_table(include_str!("fr.txt"));
        assert!(!t.is_empty());
        for (i, (k, v)) in t.iter().enumerate() {
            assert!(!k.is_empty(), "empty key at {i}");
            assert!(!v.is_empty(), "empty text for {k}");
            assert!(t[..i].iter().all(|(k2, _)| k2 != k), "duplicate key {k}");
        }
    }

    #[test]
    fn normalize_index_replaces_numbers_and_mid_bands() {
        assert_eq!(normalize_index("Gain 2"), "Gain N");
        assert_eq!(normalize_index("Band 3 Frequency"), "Band N Frequency");
        assert_eq!(normalize_index("Mid A Low Frequency"), "Mid N Low Frequency");
        assert_eq!(normalize_index("Mid B"), "Mid N");
        assert_eq!(normalize_index("Q"), "Q");
        assert_eq!(normalize_index("A"), "A");
    }

    #[test]
    fn every_toolbox_entry_has_a_french_text() {
        let missing: Vec<String> = crate::toolbox::catalog_entries()
            .iter()
            .filter(|e| e.listed() && e.available() && fr_for(&e.key()).is_none())
            .map(|e| e.key())
            .collect();
        assert!(missing.is_empty(), "missing French texts: {}", missing.join(", "));
    }

    /// Every visible Properties label of every catalog cell, family variant and native preset
    /// (settings + controls) has a French explanation.
    #[test]
    fn every_property_label_has_a_french_text() {
        let mut missing = Vec::new();
        let cell = |class: &str, missing: &mut Vec<String>| {
            for c in sigma100::params::controls(class) {
                if fr_prop(class, &c.label).is_none() {
                    missing.push(format!("{class}:{}", c.label));
                }
            }
        };
        for e in crate::toolbox::catalog_entries().iter().filter(|e| e.listed() && e.available()) {
            if let Some(p) = e.preset {
                let pr = &sigma100::native::PRESETS[p];
                let b = (pr.build)(1);
                let g = b.generator();
                for s in g.settings() {
                    if fr_prop(g.class(), &s.label).is_none() {
                        missing.push(format!("{}:{}", g.class(), s.label));
                    }
                }
                for c in g.controls() {
                    if fr_ctl(g.class(), &c.label).is_none() {
                        missing.push(format!("{}:{}", g.class(), c.label));
                    }
                }
            } else if e.family.is_some() {
                if let Some(f) = crate::families::family_of(&e.class) {
                    for (m, _) in &f.members {
                        cell(m, &mut missing);
                    }
                }
            } else {
                cell(&e.class, &mut missing);
            }
        }
        assert!(missing.is_empty(), "missing French prop texts: {}", missing.join(", "));
    }

    #[test]
    fn every_family_attribute_has_a_french_text() {
        let missing: Vec<&str> = crate::families::families()
            .iter()
            .flat_map(|f| f.attrs.iter())
            .map(|a| a.name)
            .filter(|n| fr_prop_attr(n).is_none())
            .collect();
        assert!(missing.is_empty(), "missing French attr texts: {}", missing.join(", "));
    }

    /// Labels hovered in the mixer matrix and in the native crossover designer, whose class is
    /// known (so they live under `prop:Native.Mixer:` / `prop:Native.Crossover:`).
    #[test]
    fn mixer_and_crossover_editor_labels_have_a_french_text() {
        let mut missing = Vec::new();
        for label in [
            "Channels",
            "Inputs",
            "Outputs",
            "Mode",
            "Pin",
            "Position",
            "Slew",
            "A",
            "B",
            "Crosspoint gain",
            "The only input",
            "Selected by the control pin",
            "Route this input",
            "Input A",
            "Input B",
            "Routed by the control pin",
            "Carry the routed input",
            "Route this input instead",
            "Link corners",
            "Invert",
            "Low Invert",
            "High Invert",
            "Phase-aligned",
            "Phase-aligned (disabled)",
        ] {
            if fr_prop("Native.Mixer", label).is_none() && fr_prop("Native.Crossover", label).is_none() {
                missing.push(label);
            }
        }
        assert!(missing.is_empty(), "missing mixer/crossover prop texts: {}", missing.join(", "));
    }

    /// Every label passed to `hover_ui` / `hover_ui_en` in the Properties editors.
    #[test]
    fn every_ui_label_has_a_french_text() {
        let missing: Vec<&str> = [
            "Filter Type",
            "Name",
            "Advanced (raw coefficients)",
            "Delay unit",
            "Max delay",
            "Delay reserve",
            "Reserve more (live tuning)",
            "Reserve up to",
            "Compression curve",
            "Threshold",
            "Ratio",
            "Expander ratio",
            "Knee %",
            "Gain curve",
            "Gain curve in Advanced",
            "Edit as curve",
            "Mode",
            "Standard",
            "Breakpoints",
            "Knee",
            "Hard",
            "Soft",
            "Reset 1:1",
            "Breakpoints list",
            "Remove",
            "Add point",
            "Computed from the controls",
            "Set by its control above",
            "Raw coefficient",
            "Zero delay warning",
            "Input N",
            "Output N",
            "Channel N",
            "Crossover filter design",
            "Second-order filter",
            "First-order filter",
            "Parametric EQ (multi-band)",
            "Show phase",
            "Link Enable",
            "High-pass edge",
            "Low-pass edge",
            "Corner Freq",
            "Gain",
            "Mid Band",
            "High Pass",
            "Low Pass",
            "Invert",
            "Low-High",
            "Low-Mid",
            "Mid-High",
            "not on 2-way",
            "Invert high 2-way",
            "EQ filter type",
            "Algorithm",
            "Band frequency",
            "Boost",
            "Width",
            "Band gain",
            "First-order filter type",
            "Filter frequency",
            "Filter gain",
            "Add band",
            "Remove band",
            "Bypass",
            "Delete band",
            "Limiter with Indicator",
            "Limiter info",
            "Live:",
            "limiting",
            "active flag",
            "Ratio (plot)",
            "Gate",
            "Gate ratio",
            "Aux-ADC channel",
            "GPIO pin",
            "Crossover channels",
            "Panel",
            "Pin",
            "Hardware",
            "Pot",
            "Selector",
            "Aux ADC",
            "Zones",
            "Bit N",
            "Remove pin",
            "Add pin",
            "Encoding",
            "Otherwise",
            "No pin high",
            "Mapping",
            "Selects",
            "Inputs",
            "Pass this input",
            "Select pin chooses",
            "GPIO chooses",
            "Pot chooses",
            "Index 0",
            "Cases",
            "Pass this case",
            "Case pin chooses",
            "GPIO chooses case",
            "Remove case",
            "Move down",
            "Move up",
            "Open case",
            "Add case",
            "Transition",
            "Slewed (clickless)",
            "Instant",
            "DSP budget",
            "Program",
            "Memory",
            "Parameters",
            "Switching",
            "Total",
            "Compile costs",
            "No variant",
            "Link corners",
            "Low corner",
            "High corner",
            "Link bands",
            "Add unit",
            "Remove unit",
        ]
        .into_iter()
        .filter(|l| fr_ui(l).is_none())
        .collect();
        assert!(missing.is_empty(), "missing French UI texts: {}", missing.join(", "));
    }
}

/// The tooltip-layer flag: read from the settings file once, then kept in sync by
/// [`set_enabled`].
fn enabled_flag() -> &'static AtomicBool {
    static ENABLED: OnceLock<AtomicBool> = OnceLock::new();
    ENABLED.get_or_init(|| AtomicBool::new(crate::settings::load_help_fr()))
}

/// Whether the user enabled the French tooltip layer (`ui.help_fr` in `ui.txt`).
pub fn is_enabled() -> bool {
    enabled_flag().load(Ordering::Relaxed)
}

/// Remember the tooltip-layer choice for the current session (see [`is_enabled`]).
pub fn set_enabled(on: bool) {
    enabled_flag().store(on, Ordering::Relaxed);
}

/// A tooltip drawn on the current pass (toolbox or Properties): its text and the rect of the
/// hovered item.
#[derive(Clone)]
struct VisibleTooltip {
    rect: egui::Rect,
    text: String,
}

impl Default for VisibleTooltip {
    fn default() -> Self {
        Self { rect: egui::Rect::NOTHING, text: String::new() }
    }
}

fn visible_tooltip_id() -> egui::Id {
    egui::Id::unique("help_visible_tooltip")
}

/// Show a tooltip on `resp`: the English text `en` if any, then — while the French layer is
/// enabled — a `---` separator and the French text `fr` in a lighter grey. Space copies the whole
/// tooltip (see [`remember_visible_tooltip`]).
pub(crate) fn hover_with_fr(resp: egui::Response, en: Option<&str>, fr: Option<&str>) -> egui::Response {
    let en = en.filter(|s| !s.is_empty());
    let fr = if is_enabled() { fr.filter(|s| !s.is_empty()) } else { None };
    if en.is_none() && fr.is_none() {
        return resp;
    }
    let rect = resp.rect;
    resp.on_hover_ui(|ui| {
        ui.set_max_width(ui.spacing().tooltip_width);
        if let Some(en) = en {
            ui.add(egui::Label::new(en));
        }
        if let Some(fr) = fr {
            if en.is_some() {
                ui.add(egui::Label::new(egui::RichText::new("---").color(ui.visuals().weak_text_color())));
            }
            let grey = if ui.visuals().dark_mode { 190 } else { 120 };
            ui.add(egui::Label::new(egui::RichText::new(fr).color(egui::Color32::from_gray(grey))));
        }
        let full = match (en, fr) {
            (Some(en), Some(fr)) => format!("{en}\n\n---\n\n{fr}"),
            (Some(en), None) => en.to_owned(),
            (None, Some(fr)) => fr.to_owned(),
            (None, None) => String::new(),
        };
        remember_visible_tooltip(ui.ctx(), rect, &full);
    })
}

/// Remember the tooltip just drawn, so that `copy_tooltip_on_space` can copy it on the next pass.
/// Called inside `on_hover_ui`, which only runs while the tooltip is actually shown.
pub(crate) fn remember_visible_tooltip(ctx: &egui::Context, rect: egui::Rect, text: &str) {
    ctx.data_mut(|d| {
        d.insert_temp(visible_tooltip_id(), VisibleTooltip { rect, text: text.to_owned() });
    });
}

/// If a toolbox tooltip was shown on the previous pass, the pointer is still over its item and
/// Space is pressed, copy the tooltip text to the clipboard and return it. The key is consumed so
/// it cannot click a focused button; a focused text edit keeps priority (Space types a space).
pub(crate) fn copy_tooltip_on_space(ctx: &egui::Context) -> Option<String> {
    let target = ctx.data_mut(|d| d.remove_temp::<VisibleTooltip>(visible_tooltip_id()))?;
    let over_item = ctx.pointer_latest_pos().is_some_and(|p| target.rect.contains(p));
    if !over_item || ctx.text_edit_focused() {
        return None;
    }
    if !ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Space)) {
        return None;
    }
    ctx.copy_text(target.text.clone());
    Some(target.text)
}
