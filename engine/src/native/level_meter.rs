//! `Native.LevelMeter`: a one-channel level meter with no audio output, read back over the
//! control port.
//!
//! It runs SigmaStudio's own mono envelope code (`MonoEnvelopeDetectAlg` for RMS,
//! `MonoEnvelopePeakAlg` for peak) on its single input, exactly as [`super::envelope`] does for one
//! channel, but the level it would send out of `_out` goes to a `level` data-RAM word instead of an
//! output pin. That word is a live-readback slot ([`NativeGen::readback_slots`]): the compiler
//! exposes it as a [`crate::compile::ReadbackPoint`] with its Data Capture setting, so a host can
//! meter it like a `ReadBackAlg` tap.
//!
//! Settings: `Mode` (RMS / Peak, structural: the two cells have different code), and the cells'
//! Parameter-RAM words `Hold` (ms, 0 by default) and `Decay` (dB/s, 40 by default); RMS also has
//! its `RMS TC` (dB/s, 120 by default, SigmaStudio's host default).

use super::{channels, Body, NativeControl, NativeGen, NativeSetting, ReadbackSlot, Reference, SettingKind};
use crate::compile::ReadbackKind;
use crate::schematic::Ic;
use serde::{Deserialize, Serialize};

/// Class name.
pub const CLASS: &str = "Native.LevelMeter";

/// SigmaStudio cells whose behaviour this block covers. None are hidden in its favour: they are
/// already covered by [`super::envelope`] and this meter has no audio output (it replaces no cell).
pub const REPLACES: &[&str] = &[];

/// The data-RAM word holding the measured level (a 5.23 value), exposed for live readback.
pub const LEVEL_SLOT: &str = "level";

/// Which SigmaStudio detector the meter follows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum MeterMode {
    /// Mean square through a double-precision one-pole average (`MonoEnvelopeDetectAlg`).
    #[default]
    Rms,
    /// `|x|` (`MonoEnvelopePeakAlg`).
    Peak,
}

/// Every mode, in the Mode setting's order.
const MODES: [MeterMode; 2] = [MeterMode::Rms, MeterMode::Peak];

impl MeterMode {
    /// The SigmaStudio cell.
    pub fn reference_class(self) -> &'static str {
        match self {
            MeterMode::Rms => "MonoEnvelopeDetectAlg",
            MeterMode::Peak => "MonoEnvelopePeakAlg",
        }
    }

    /// Whether it averages (has an RMS TC).
    pub fn averages(self) -> bool {
        matches!(self, MeterMode::Rms)
    }

    /// The cell's coefficients (template base name → native name), in declaration order.
    fn coeffs(self) -> &'static [(&'static str, &'static str)] {
        match self {
            MeterMode::Rms => &[("RMS", "rms_tc"), ("hold", "hold"), ("decay", "decay")],
            MeterMode::Peak => &[("hold", "hold"), ("decay", "decay")],
        }
    }
}

/// Scratch words the channel reuses (written and read within one sample's code).
const SHARED: &[&str] = &["val", "x_sq_hi", "x_sq_lo"];

/// Settings of a [`CLASS`] block.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LevelMeter {
    /// The detector. Structural.
    pub mode: MeterMode,
    /// SigmaStudio's "RMS TC" (dB/s; RMS mode only). Tunable.
    pub rms_tc_dbps: f64,
    /// SigmaStudio's "Hold" (ms). Tunable.
    pub hold_ms: f64,
    /// SigmaStudio's "Decay" (dB/s). Tunable.
    pub decay_dbps: f64,
}

impl Default for LevelMeter {
    /// RMS, TC 120 dB/s, no hold, decay 40 dB/s.
    fn default() -> LevelMeter {
        LevelMeter { mode: MeterMode::Rms, rms_tc_dbps: 120.0, hold_ms: 0.0, decay_dbps: 40.0 }
    }
}

impl LevelMeter {
    /// UI values in the reference cell's control order.
    fn values(&self) -> Vec<f64> {
        if self.mode.averages() {
            vec![self.rms_tc_dbps, self.hold_ms, self.decay_dbps]
        } else {
            vec![self.hold_ms, self.decay_dbps]
        }
    }

    fn values_mut(&mut self) -> Vec<&mut f64> {
        if self.mode.averages() {
            vec![&mut self.rms_tc_dbps, &mut self.hold_ms, &mut self.decay_dbps]
        } else {
            vec![&mut self.hold_ms, &mut self.decay_dbps]
        }
    }
}

impl NativeGen for LevelMeter {
    fn class(&self) -> &'static str {
        CLASS
    }

    /// One audio input (a tap off the signal), no audio output.
    fn pins(&self) -> (Vec<String>, Vec<String>) {
        (vec!["Input".into()], vec![])
    }

    fn body(&self) -> Result<Body, String> {
        let class = self.mode.reference_class();
        let mut lines = channels::template_channel(class, 0, self.mode.coeffs(), SHARED)?;
        // No output pin: the envelope's final `_out` word (declared and stored) becomes the
        // readback slot instead.
        let out = "O0_out";
        for line in &mut lines {
            *line = line.replace(out, LEVEL_SLOT);
        }
        Ok(Body { lines, layout: "I0".into() })
    }

    fn coeff_values(&self) -> Vec<f64> {
        let class = self.mode.reference_class();
        channels::sigma_values(class, &self.values(), self.mode.coeffs().len())
    }

    fn structure_key(&self) -> String {
        format!("{CLASS} mode={:?}", self.mode)
    }

    fn controls(&self) -> Vec<NativeControl> {
        let class = self.mode.reference_class();
        let first = if self.mode.averages() { 0 } else { 1 };
        let labels = ["RMS TC", "Hold", "Decay"];
        (first..3)
            .enumerate()
            .map(|(k, l)| {
                let mut c = channels::control_like(class, k, labels[l].into(), vec![k]);
                if labels[l] == "Decay" {
                    c.default = LevelMeter::default().decay_dbps;
                }
                c
            })
            .collect()
    }

    fn control_value(&self, k: usize) -> Option<f64> {
        self.values().get(k).copied()
    }

    fn set_control(&mut self, k: usize, value: f64) -> bool {
        match self.values_mut().into_iter().nth(k) {
            Some(v) => {
                *v = value;
                true
            }
            None => false,
        }
    }

    /// Mode (structural).
    fn settings(&self) -> Vec<NativeSetting> {
        vec![NativeSetting::structural(
            "Mode",
            SettingKind::Choice(["RMS", "Peak"].into_iter().map(String::from).collect()),
            "RMS: smoothed mean square. Peak: |x|.",
        )]
    }

    fn setting_value(&self, k: usize) -> Option<u32> {
        match k {
            0 => MODES.iter().position(|d| *d == self.mode).map(|p| p as u32),
            _ => None,
        }
    }

    fn set_setting(&mut self, k: usize, value: u32) -> bool {
        match k {
            0 => self.mode = MODES[(value as usize).min(MODES.len() - 1)],
            _ => return false,
        }
        true
    }

    fn sanitize(&mut self) {
        let d = LevelMeter::default();
        channels::finite(&mut self.rms_tc_dbps, d.rms_tc_dbps);
        channels::finite(&mut self.hold_ms, d.hold_ms);
        channels::finite(&mut self.decay_dbps, d.decay_dbps);
    }

    /// One SigmaStudio envelope cell (P1 in), its `_out` left open: the meter reads the value
    /// through [`NativeGen::readback_slots`], not an output pin.
    fn reference(&self) -> Reference {
        let mut ic = Ic::new();
        let mut r = Reference::default();
        let class = self.mode.reference_class();
        let id = ic.add(class, self.coeff_values());
        r.inputs.push(vec![channels::cell_pin(id, class, 0, true, 0)]);
        r.ic = ic;
        r
    }

    /// The envelope's level word, metered as a signal level.
    fn readback_slots(&self) -> Vec<ReadbackSlot> {
        vec![ReadbackSlot { slot: LEVEL_SLOT.into(), label: LEVEL_SLOT, kind: ReadbackKind::Signal }]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compile::compile_ic;
    use crate::schematic::{Boundary, PinRef};
    use crate::sim::{word, Sim};

    /// DC 0.5 (written as an IC input) → LevelMeter: the block costs the reference cell's 31
    /// instructions, its level word reads back as the mean square 0.25 once settled, and the
    /// readback point carries its Data Capture setting.
    #[test]
    fn level_meter_compiles_meters_and_reads_back() {
        let mut ic = Ic::new();
        let i = ic.add_boundary("ICSigma100In", Boundary::In { in_channels: 2 });
        let m = ic.add_native(crate::native::NativeBlock::LevelMeter(LevelMeter::default()));
        ic.connect(PinRef { cell: i, pin: 1 }, PinRef { cell: m, pin: 1 });
        let p = compile_ic(&ic).unwrap();

        let cost = p.cell_cost.iter().find(|c| c.cell == m).unwrap();
        assert_eq!((cost.instructions, cost.coeffs), (31, 3));

        let pts = p.readback_points();
        assert_eq!(pts.len(), 1);
        assert_eq!((pts[0].label.as_str(), pts[0].kind), ("level", ReadbackKind::Signal));
        assert!(pts[0].capture_word().is_some(), "the level store has a Data Capture setting");

        let mut sim = Sim::new(&p);
        sim.run(20_000, |_| vec![word(0.5), 0]);
        let level = sim.read_data(pts[0].addr) as f64 / 8_388_608.0;
        assert!((level - 0.25).abs() < 1e-3, "RMS level {level}");
    }
}
