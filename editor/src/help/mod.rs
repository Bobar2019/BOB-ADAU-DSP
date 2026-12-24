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
