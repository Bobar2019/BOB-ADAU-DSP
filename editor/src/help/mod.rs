//! French tooltip layer for the toolbox cells (Help ▸ "Show French tooltips").
//!
//! The keys are the SigmaStudio catalog class names, the same used by `sigma100::params::schema`
//! and the toolbox entries; the French texts live in `fr::FR`, maintained by hand (see `fr.rs`).

pub mod fr;

/// The French description for catalog class `class`, if one has been written yet.
pub fn fr_for(class: &str) -> Option<&'static str> {
    fr::FR.iter().find(|(c, _)| *c == class).map(|(_, text)| *text)
}

/// Whether the user enabled the French tooltip layer (`ui.help_fr` in `ui.txt`).
pub fn is_enabled() -> bool {
    crate::settings::load_help_fr()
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
