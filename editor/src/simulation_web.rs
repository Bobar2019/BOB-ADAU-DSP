//! Web stub of the Simulation: the browser build has no audio backend or simulator thread yet.
//!
//! Keeps the editor's simulation surface (`enabled`, the selector simulation hook and the
//! per-frame hooks) compiling and inert; the Device menu explains it is desktop-only.

use super::*;

/// Simulation state as seen by the rest of the editor (always off in the browser).
#[derive(Default)]
pub(crate) struct Simulation {
    pub(crate) enabled: bool,
}

impl App {
    /// The simulated board's pin levels changed: recompute lit cases (no simulation in the web build).
    pub(crate) fn simulation_follow_selector(&mut self, _sel: &Selector, _s: &SimState) {}

    /// Per-frame simulation tick (nothing to drive without a simulator).
    pub(crate) fn simulation_logic(&mut self) {}

    /// The Simulation panel window (not offered in the web build).
    pub(crate) fn simulation_window(&mut self, _ctx: &egui::Context) {}
}
