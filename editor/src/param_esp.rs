//! `PARAM ESP` export glue: describe the editor's design as compiler-agnostic [`BlockSpec`]s and
//! let [`sigma100::esp_config`] resolve them against the compiled program (Parameter RAM addresses
//! and defaults, SafeLoad registers, live-capture words). See `docs/PARAM-ESP-FORMAT.md`.

use super::*;
use crate::designs::XoCorner;
use sigma100::esp_config::{self, BlockSpec, EspConfig, ParamFormat, ParamRef, UiParam};
use sigma100::native::{MeterMode, NativeBlock};
use std::collections::HashSet;

/// Latin accented letter → its ASCII base, so titles make readable ids.
fn fold(ch: char) -> Option<char> {
    Some(match ch {
        'à' | 'â' | 'ä' | 'á' | 'ã' | 'å' | 'æ' => 'a',
        'À' | 'Â' | 'Ä' | 'Á' | 'Ã' | 'Å' | 'Æ' => 'A',
        'ç' => 'c',
        'Ç' => 'C',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'É' | 'È' | 'Ê' | 'Ë' => 'E',
        'î' | 'ï' | 'í' | 'ì' => 'i',
        'Î' | 'Ï' | 'Í' | 'Ì' => 'I',
        'ñ' => 'n',
        'Ñ' => 'N',
        'ô' | 'ö' | 'ó' | 'ò' | 'õ' | 'ø' | 'œ' => 'o',
        'Ô' | 'Ö' | 'Ó' | 'Ò' | 'Õ' | 'Ø' | 'Œ' => 'O',
        'ù' | 'û' | 'ü' | 'ú' => 'u',
        'Ù' | 'Û' | 'Ü' | 'Ú' => 'U',
        'ÿ' => 'y',
        _ => return None,
    })
}

/// Lower-case ASCII slug (`Stereo Bass Boost` → `stereo_bass_boost`).
fn slug(text: &str) -> String {
    let mut out = String::new();
    let mut last_sep = true;
    for ch in text.chars() {
        let ch = fold(ch).unwrap_or(ch);
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            last_sep = false;
        } else if !last_sep {
            out.push('_');
            last_sep = true;
        }
    }
    out.trim_end_matches('_').to_string()
}

/// `base`, or `base_<suffix>` / `base_<suffix>_<k>` when already taken, so every control id is
/// unique and stable.
fn unique_slug(used: &mut HashSet<String>, base: String, suffix: &str) -> String {
    if used.insert(base.clone()) {
        return base;
    }
    let stem = format!("{base}_{suffix}");
    if used.insert(stem.clone()) {
        return stem;
    }
    let mut k = 2u32;
    loop {
        let s = format!("{stem}_{k}");
        if used.insert(s.clone()) {
            return s;
        }
        k += 1;
    }
}

/// Which web widget suits the block (`slider_db`, `toggle`, `eq`, `crossover`, `select`, `numeric`,
/// `params`).
fn widget_for(n: &Node) -> &'static str {
    if let Some(nb) = &n.native {
        return match nb {
            NativeBlock::Gain(_) => "slider_db",
            NativeBlock::Eq(_) => "eq",
            NativeBlock::Crossover(_) => "crossover",
            NativeBlock::Mixer(_) => "select",
            NativeBlock::Delay(_) => "numeric",
            NativeBlock::LevelMeter(_) => "params",
            _ => "params",
        };
    }
    if n.eq.is_some() || n.mbeq.is_some() {
        return "eq";
    }
    if n.xover.is_some() {
        return "crossover";
    }
    if n.fo.is_some() {
        return "params";
    }
    if n.index_mux().is_some() {
        return "select";
    }
    if let (Some(class), Some(layout)) = (n.schema_class(), n.layout()) {
        let mut kinds: Vec<params::Kind> = Vec::new();
        for (k, c) in params::controls(class).iter().enumerate() {
            if layout.counts.get(k).copied().unwrap_or(0) > 0 {
                kinds.push(c.kind);
            }
        }
        if kinds.len() == 1 {
            return match kinds[0] {
                params::Kind::GainDb | params::Kind::LevelDb => "slider_db",
                params::Kind::Boolean => "toggle",
                _ => "numeric",
            };
        }
    }
    "params"
}

/// A selector / index word (`int28`) or an ordinary 5.23 coefficient.
fn param_format(n: &Node, name: &str) -> ParamFormat {
    let lname = name.to_ascii_lowercase();
    let selector = n.index_mux().is_some() || n.selector.is_some();
    let int28 = selector
        && (lname.contains("select")
            || lname.contains("index")
            || lname.contains("mux")
            || lname.contains("route")
            || lname.contains("case"));
    if int28 {
        ParamFormat::Int28
    } else {
        ParamFormat::Q5_23
    }
}

/// The block's business-level parameters in human units (gain dB, frequency Hz, Q, mute, …), with
/// their slider ranges when the block's metadata provides them.
fn ui_params_for(n: &Node) -> Vec<UiParam> {
    let mut out = Vec::new();
    if let Some(nb) = &n.native {
        let gen = nb.generator();
        for (k, c) in gen.controls().iter().enumerate() {
            let Some(value) = gen.control_value(k) else { continue };
            out.push(UiParam {
                name: c.label.clone(),
                value,
                min: Some(c.min),
                max: Some(c.max),
                unit: c.unit.map(str::to_string),
            });
        }
        for (k, s) in gen.settings().iter().enumerate() {
            if s.structural {
                continue;
            }
            let Some(v) = gen.setting_value(k) else { continue };
            let (min, max) = match &s.kind {
                sigma100::native::SettingKind::Flag => (Some(0.0), Some(1.0)),
                sigma100::native::SettingKind::Count { min, max } => {
                    (Some(f64::from(*min)), Some(f64::from(*max)))
                }
                sigma100::native::SettingKind::Choice(o) => {
                    (Some(0.0), Some(o.len().saturating_sub(1) as f64))
                }
            };
            out.push(UiParam { name: s.label.clone(), value: f64::from(v), min, max, unit: None });
        }
        return out;
    }
    if let Some(d) = n.mbeq.as_ref().or(n.eq.as_ref()) {
        let multi = d.bands.len() > 1;
        for (i, b) in d.bands.iter().enumerate() {
            let tag = if multi { format!("Band {} ", i + 1) } else { String::new() };
            out.push(UiParam {
                name: format!("{tag}Freq"),
                value: b.freq_hz,
                min: None,
                max: None,
                unit: Some("Hz".into()),
            });
            out.push(UiParam {
                name: format!("{tag}Gain"),
                value: b.gain_db,
                min: None,
                max: None,
                unit: Some("dB".into()),
            });
            out.push(UiParam { name: format!("{tag}Q"), value: b.q, min: None, max: None, unit: None });
        }
        return out;
    }
    if let Some(d) = &n.fo {
        out.push(UiParam {
            name: "Frequency".into(),
            value: d.freq_hz,
            min: None,
            max: None,
            unit: Some("Hz".into()),
        });
        if designs::fo_uses_gain(d.kind) {
            out.push(UiParam {
                name: "Gain".into(),
                value: d.gain_db,
                min: None,
                max: None,
                unit: Some("dB".into()),
            });
        }
        return out;
    }
    if let Some(d) = &n.xover {
        for (c, _) in d.corners() {
            let name = match c {
                XoCorner::Low => "Corner Low",
                XoCorner::MidLow => "Corner Mid Low",
                XoCorner::MidHigh => "Corner Mid High",
                XoCorner::High => "Corner High",
            };
            out.push(UiParam {
                name: name.into(),
                value: d.corner_hz(c),
                min: None,
                max: None,
                unit: Some("Hz".into()),
            });
        }
        return out;
    }
    if let (Some(class), Some(layout)) = (n.schema_class(), n.layout()) {
        let ctrls = params::controls(class);
        if !ctrls.is_empty() && n.controls.len() == layout.value_count() {
            for (k, c) in ctrls.iter().enumerate() {
                if layout.counts.get(k).copied().unwrap_or(0) == 0 {
                    continue;
                }
                let Some(&v) = n.controls.get(layout.value_index(k, 0)) else { continue };
                out.push(UiParam {
                    name: c.label.clone(),
                    value: v,
                    min: Some(c.min),
                    max: Some(c.max),
                    unit: c.unit.clone(),
                });
            }
        }
    }
    out
}

impl App {
    /// Build the ESP32 configuration model for compiled program `p`: one control per tunable
    /// block, its Parameter RAM registers (same addresses as `PARAM.h`), and the live meters.
    pub(crate) fn esp_config(&self, p: &compile::CompiledProgram) -> EspConfig {
        // Cell id -> its coeff words `[start, end)` and owning node (same walk as PARAM.h).
        let mut cells = Vec::new();
        let mut start = 0u16;
        for c in &p.cell_cost {
            let end = start + c.coeffs;
            cells.push((c.cell, self.node_of_cell(c.cell), start, end));
            start = end;
        }
        let mut node_params: Vec<Vec<ParamRef>> = vec![Vec::new(); self.nodes.len()];
        let mut internal: Vec<(u32, Vec<ParamRef>)> = Vec::new();
        for (name, addr) in &p.spi_map {
            let found = cells.iter().find(|&&(_, _, s, e)| *addr >= s && *addr < e).copied();
            let (owner, cell_id) = match found {
                Some((cell, owner, _, _)) => (owner, cell),
                None => (None, u32::MAX),
            };
            match owner {
                Some(i) => {
                    let format = param_format(&self.nodes[i], name);
                    node_params[i].push(ParamRef { name: name.clone(), addr: *addr, format });
                }
                None => {
                    let idx = match internal.iter().position(|(c, _)| *c == cell_id) {
                        Some(k) => k,
                        None => {
                            internal.push((cell_id, Vec::new()));
                            internal.len() - 1
                        }
                    };
                    internal[idx].1.push(ParamRef {
                        name: name.clone(),
                        addr: *addr,
                        format: ParamFormat::Q5_23,
                    });
                }
            }
        }
        let mut node_cells: Vec<Vec<u32>> = vec![Vec::new(); self.nodes.len()];
        for &(cell, owner, _, _) in &cells {
            if let Some(i) = owner {
                node_cells[i].push(cell);
            }
        }
        let has_readback = |cell_ids: &[u32]| -> bool {
            p.readback_points().iter().any(|rb| rb.capture.is_some() && cell_ids.contains(&rb.cell_id))
        };

        let mut used: HashSet<String> = HashSet::new();
        let mut blocks: Vec<BlockSpec> = Vec::new();
        for (i, n) in self.nodes.iter().enumerate() {
            let params = std::mem::take(&mut node_params[i]);
            let cell_ids = node_cells[i].clone();
            let ui_params = ui_params_for(n);
            let level_meter = matches!(n.native, Some(NativeBlock::LevelMeter(_)));
            if params.is_empty() && ui_params.is_empty() && !level_meter && !has_readback(&cell_ids) {
                continue;
            }
            let base = slug(&n.title());
            let base = if base.is_empty() { format!("block_{}", n.id) } else { base };
            let id = unique_slug(&mut used, base, &n.id.to_string());
            let block_type = match &n.kind {
                Kind::Cell(c) => c.clone(),
                Kind::In { .. } => "Input".into(),
                Kind::Out { .. } => "Output".into(),
                Kind::Group => "Group".into(),
                Kind::PortIn { .. } => "PortIn".into(),
                Kind::PortOut { .. } => "PortOut".into(),
            };
            let meter_mode = match &n.native {
                Some(NativeBlock::LevelMeter(m)) => Some(
                    match m.mode {
                        MeterMode::Rms => "rms",
                        MeterMode::Peak => "peak",
                    }
                    .to_string(),
                ),
                _ => None,
            };
            blocks.push(BlockSpec {
                id,
                label: n.title(),
                block_type,
                widget: widget_for(n).into(),
                ui_params,
                params,
                cells: cell_ids,
                meter_mode,
            });
        }
        for (cell_id, params) in internal {
            let (base, label) = if cell_id == u32::MAX {
                ("unassigned".to_string(), "Unassigned parameters".to_string())
            } else {
                (format!("internal_cell_{cell_id}"), format!("Internal cell {cell_id}"))
            };
            let id = unique_slug(&mut used, base, &cell_id.to_string());
            blocks.push(BlockSpec {
                id,
                label,
                block_type: "Internal".into(),
                widget: "params".into(),
                ui_params: Vec::new(),
                params,
                cells: if cell_id == u32::MAX { Vec::new() } else { vec![cell_id] },
                meter_mode: None,
            });
        }
        let compiler_mode = match self.compiler {
            CompilerMode::Optimised => "optimised",
            CompilerMode::Compatible => "compatible",
        };
        esp_config::build(&self.doc_name(), compiler_mode, FS as u32, p, &self.hw, &blocks)
    }

    /// Pretty JSON of [`App::esp_config`] plus `(controls, meters)` counts for the status bar.
    pub(crate) fn esp_config_json(&self, p: &compile::CompiledProgram) -> (String, usize, usize) {
        let cfg = self.esp_config(p);
        (esp_config::to_json(&cfg), cfg.controls.len(), cfg.meters.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sigma100::esp_config::crc32_ieee;

    fn test_config_dir(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("adau-editor-{tag}-{}", std::process::id()));
        std::env::set_var("XDG_CONFIG_HOME", &dir);
        dir
    }

    #[test]
    fn exported_esp_config_fingerprints_the_exported_boot_image() {
        let cfg = test_config_dir("param-esp");
        let dir = std::env::temp_dir().join(format!("adau-editor-param-esp-out-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut app = App::new();
        app.open_example(2);
        app.export_to(dir.clone());
        let p = app.last.clone().expect("example compiles");
        let (json, _, _) = app.esp_config_json(&p);

        // The ESP JSON fingerprint is taken from the very same bytes `export_to` wrote as the
        // self-boot image (`adau_boot.bin`), so the two exports always describe one build.
        let bin = std::fs::read(dir.join("adau_boot.bin")).unwrap();
        let crc = crc32_ieee(&bin);
        assert!(json.contains(&format!("\"boot_size\": {}", bin.len())), "{json}");
        assert!(json.contains(&format!("\"boot_crc32\": {crc}")), "{json}");
        assert!(json.contains(&format!("\"boot_crc32_hex\": \"0x{crc:08X}\"")), "{json}");
        assert!(json.contains("\"compiler_mode\": \"optimised\""), "{json}");
        let blocks = sigma100::download::decode_blocks_at(&bin).unwrap();
        let (offset, block) = blocks
            .iter()
            .find(|(_, b)| b.address == sigma100::download::addr::PARAM_RAM)
            .expect("adau_boot.bin has a Parameter RAM block");
        assert!(json.contains(&format!("\"boot_param_ram_offset\": {offset}")), "{json}");
        assert!(json.contains(&format!("\"boot_param_ram_words\": {}", block.data.len() / 4)), "{json}");
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(cfg);
    }
}
