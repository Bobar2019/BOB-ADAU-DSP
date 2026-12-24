//! French tooltip layer for the toolbox cells (Help ▸ "Show French tooltips").
//!
//! The texts live in `fr.txt`, a hand-maintained plain-text table keyed by catalog class name,
//! `native:<preset label>` or `family:<id>`; it is embedded in the binary at build time.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;

/// `(key, text)` pairs parsed once from `fr.txt`.
fn table() -> &'static [(String, String)] {
    static TABLE: OnceLock<Vec<(String, String)>> = OnceLock::new();
    TABLE.get_or_init(|| parse_table(include_str!("fr.txt")))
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

/// The French description for `key` (class name, `native:<label>` or `family:<id>`), if written.
pub fn fr_for(key: &str) -> Option<&'static str> {
    table().iter().find(|(k, _)| k == key).map(|(_, text)| text.as_str())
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
        let t = table();
        assert!(!t.is_empty());
        for (i, (k, v)) in t.iter().enumerate() {
            assert!(!k.is_empty(), "empty key at {i}");
            assert!(!v.is_empty(), "empty text for {k}");
            assert!(t[..i].iter().all(|(k2, _)| k2 != k), "duplicate key {k}");
        }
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

/// A toolbox tooltip drawn on the current pass: its text and the rect of the hovered item.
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
