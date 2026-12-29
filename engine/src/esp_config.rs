//! `PARAM ESP`: the machine-readable companion of `PARAM.h`, a JSON document (schema v1) an
//! ESP32 web interface (`BOB-DSP`) can load to build its controls and poll the live meters.
//!
//! The addresses and default words come straight from a [`CompiledProgram`]: the same `spi_map`
//! / `param_ram_words` allocation `PARAM.h` lists, and the same compiler-resolved Data Capture
//! `capture_word` ([`crate::compile::ReadbackPoint::capture_word`], already shifted by
//! [`PC_OFFSET_APPLIED`]). The editor describes the design's blocks (ids,
//! labels, widgets, business parameters) with [`BlockSpec`]s; [`build`] resolves every register
//! value and meter against the compiled program. Format specification: `docs/PARAM-ESP-FORMAT.md`.
//!
//! The root also carries what an EEPROM patcher needs to rewrite parameter words in the self-boot
//! image in place: the image's size and CRC-32, and where its Parameter RAM block starts.

use serde::Serialize;
use std::collections::HashMap;

use crate::compile::CompiledProgram;
use crate::fixed::Q5_23;
use crate::hardware::HardwareConfig;
use crate::{asm, compile, download, safeload, usbi};

/// Schema version written in every export.
pub const SCHEMA_VERSION: u32 = 1;
/// Generator tag written in every export.
pub const GENERATOR: &str = "BOB-ADAU-DSP";

/// The whole exported configuration (`bob_dsp_config.json`).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct EspConfig {
    pub schema_version: u32,
    pub generator: &'static str,
    pub project: String,
    /// Compiler mode the design was compiled with: `"optimised"` (this editor's own parameter
    /// addresses) or `"compatible"` (SigmaStudio's), the same mode `PARAM.h`'s comment names.
    pub compiler_mode: String,
    pub sample_rate: u32,
    pub i2c_addr_7bit: u16,
    pub i2c_addr_hex: String,
    pub safeload: Safeload,
    pub memory: Memory,
    /// Size in bytes of the self-boot image `program.eeprom_image(hw)` (`adau_boot.bin`).
    pub boot_size: usize,
    /// CRC-32 (IEEE 802.3) of the image's [`Self::boot_size`] bytes, see [`crc32_ieee`].
    pub boot_crc32: u32,
    /// [`Self::boot_crc32`] as `"0x%08X"`.
    pub boot_crc32_hex: String,
    /// Byte offset of the Parameter RAM block's data (`address == 0x000000`) in the image.
    pub boot_param_ram_offset: usize,
    /// Number of 32-bit words in that block (`data.len() / 4`).
    pub boot_param_ram_words: usize,
    pub controls: Vec<Control>,
    pub meters: Vec<Meter>,
}

/// ADAU1701 SafeLoad registers: up to [`safeload::SLOTS`] staged words, then IST in the core
/// control register.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Safeload {
    pub data_regs: Vec<String>,
    pub addr_regs: Vec<String>,
    pub core_ctrl_reg: String,
    pub ist_bit: u8,
}

/// Resource usage of the compiled design (words).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Memory {
    pub program_used: u32,
    pub program_max: u32,
    pub param_used: u32,
    pub param_max: u32,
    pub data_used: u32,
    pub data_max: u32,
}

/// One tunable block of the design.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Control {
    pub id: String,
    pub label: String,
    pub block_type: String,
    pub widget: String,
    pub ui_params: Vec<UiParam>,
    pub params: Vec<Param>,
}

/// A business-level parameter of a block (human units), for its web widget.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct UiParam {
    pub name: String,
    pub value: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    /// Display names of the allowed values (`select` widget: the multiplexer's input labels,
    /// in index order). Omitted when every input keeps its default name.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<String>,
}

/// How a parameter-RAM word is encoded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum ParamFormat {
    /// Signed 5.23 fixed point (`1.0` = `0x00800000`), the usual coefficient format.
    #[serde(rename = "5.23")]
    Q5_23,
    /// Signed 28.0 integer (selector / index words).
    #[serde(rename = "int28")]
    Int28,
}

/// One Parameter RAM register of a block, with its compiled default.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Param {
    pub name: String,
    pub addr: u16,
    pub addr_hex: String,
    pub format: ParamFormat,
    pub default_value: f64,
    pub default_raw_hex: String,
}

/// One live-meter capture point (a `Native.LevelMeter` or other readback tap the compiler located).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Meter {
    pub id: String,
    pub label: String,
    pub mode: String,
    pub capture_reg: String,
    pub capture_word: u16,
    pub capture_word_hex: String,
    pub format: &'static str,
    pub pc_offset_applied: u16,
}

/// One parameter address the editor assigns to a block, before its default word is resolved.
#[derive(Debug, Clone, PartialEq)]
pub struct ParamRef {
    pub name: String,
    pub addr: u16,
    pub format: ParamFormat,
}

/// What the editor knows about one block; [`build`] fills in the compiled values.
#[derive(Debug, Clone, PartialEq)]
pub struct BlockSpec {
    pub id: String,
    pub label: String,
    pub block_type: String,
    pub widget: String,
    pub ui_params: Vec<UiParam>,
    pub params: Vec<ParamRef>,
    /// Engine cell ids owned by this block (to attach its readback / meter points).
    pub cells: Vec<u32>,
    /// Meter mode for this block's readback points (`"rms"` or `"peak"`), default `"peak"`.
    pub meter_mode: Option<String>,
}

/// Constant hardware offset the compiler applies to Data Capture program steps (see
/// `compile::capture_for_store`).
pub const PC_OFFSET_APPLIED: u16 = compile::DATA_CAPTURE_PC_OFFSET;

/// CRC-32 (IEEE 802.3, the checksum of gzip/zlib/PNG): reflected polynomial `0xEDB88320`, initial
/// value `0xFFFFFFFF`, final XOR `0xFFFFFFFF`. Check value: `crc32_ieee(b"123456789") == 0xCBF43926`.
pub fn crc32_ieee(bytes: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in bytes {
        crc ^= u32::from(b);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

/// Byte offset of the Parameter RAM block's data and its word count, located through the image's
/// message stream (the layout varies with the program, so the offset is never assumed).
fn boot_param_ram(image: &[u8]) -> (usize, usize) {
    let blocks = download::decode_blocks_at(image).expect("a self-boot image decodes");
    blocks
        .into_iter()
        .find(|(_, b)| b.address == download::addr::PARAM_RAM)
        .map_or((0, 0), |(offset, b)| (offset, b.data.len() / 4))
}

/// Lower-case ASCII slug for meter ids (`Level 1` -> `level_1`).
fn slug(text: &str) -> String {
    let mut out = String::new();
    let mut last_sep = true;
    for ch in text.chars() {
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

/// Resolve `blocks` against `program`: Parameter RAM defaults, SafeLoad register map, memory
/// figures, live-capture words and the self-boot image fingerprint (`boot_*`). `Native.LevelMeter`
/// blocks feed `meters` only: they never appear in `controls`, and duplicate `label`s in either
/// table get a ` 1`, ` 2`, … suffix.
pub fn build(
    project: &str,
    compiler_mode: &str,
    sample_rate: u32,
    program: &CompiledProgram,
    hw: &HardwareConfig,
    blocks: &[BlockSpec],
) -> EspConfig {
    let i2c_addr = u16::from(usbi::UsbiConfig::default().i2c_addr_dsp);
    let slots = safeload::SLOTS;
    let data_regs = (0..slots).map(|i| format!("0x{:04X}", safeload::DATA_REG + i as u16)).collect();
    let addr_regs = (0..slots).map(|i| format!("0x{:04X}", safeload::ADDR_REG + i as u16)).collect();
    let ist_bit = (u32::from(safeload::IST).trailing_zeros()) as u8;
    let safeload =
        Safeload { data_regs, addr_regs, core_ctrl_reg: format!("0x{:04X}", safeload::CORE_REG), ist_bit };
    let memory = Memory {
        program_used: u32::from(program.program_used()),
        program_max: asm::PROGRAM_SIZE as u32,
        param_used: u32::from(program.param_used()),
        param_max: u32::from(asm::PARAM_RAM_SIZE),
        data_used: u32::from(program.data_used),
        data_max: u32::from(asm::DATA_RAM_SIZE),
    };

    let ram = program.param_ram_words(asm::PARAM_RAM_SIZE as usize);
    let readback = program.readback_points();
    let mut controls = Vec::with_capacity(blocks.len());
    let mut meters: Vec<Meter> = Vec::new();
    for b in blocks {
        // A Level Meter is a meter, not a tuning card: export it through `meters` only.
        if b.block_type != "Native.LevelMeter" {
            let mut params = Vec::with_capacity(b.params.len());
            for pr in &b.params {
                let word = ram.get(pr.addr as usize).copied().unwrap_or([0; 4]);
                let raw = u32::from_be_bytes(word);
                let default_value = match pr.format {
                    ParamFormat::Q5_23 => Q5_23::from_be_bytes(word).to_f64(),
                    ParamFormat::Int28 => f64::from(i32::from_be_bytes(word)),
                };
                params.push(Param {
                    name: pr.name.clone(),
                    addr: pr.addr,
                    addr_hex: format!("0x{:04X}", pr.addr),
                    format: pr.format,
                    default_value,
                    default_raw_hex: format!("0x{raw:08X}"),
                });
            }
            controls.push(Control {
                id: b.id.clone(),
                label: b.label.clone(),
                block_type: b.block_type.clone(),
                widget: b.widget.clone(),
                ui_params: b.ui_params.clone(),
                params,
            });
        }

        let mode = b.meter_mode.clone().unwrap_or_else(|| "peak".into());
        // A block already called "Level Meter…" needs no extra ` level` tag on its meter.
        let named_meter = b.label.to_ascii_lowercase().contains("level meter");
        for rb in readback {
            let Some(cap) = rb.capture else { continue };
            if !b.cells.contains(&rb.cell_id) {
                continue;
            }
            let tag = rb.label.rsplit_once(' ').map_or(rb.label.as_str(), |(_, t)| t);
            let tag_slug = slug(tag);
            let stem = if tag_slug.is_empty() {
                format!("{}_meter", b.id)
            } else {
                format!("{}_{}", b.id, tag_slug)
            };
            let mut id = stem.clone();
            let mut k = 2u32;
            while meters.iter().any(|m| m.id == id) {
                id = format!("{stem}_{k}");
                k += 1;
            }
            let word = cap.word();
            let label = if named_meter { b.label.clone() } else { format!("{} {}", b.label, tag) };
            meters.push(Meter {
                id,
                label,
                mode: mode.clone(),
                capture_reg: format!("0x{:04X}", compile::CAPTURE0_ADDR),
                capture_word: word,
                capture_word_hex: format!("0x{:04X}", word),
                format: "5.19",
                pc_offset_applied: PC_OFFSET_APPLIED,
            });
        }
    }
    number_duplicate_labels(&mut controls, |c| c.label.clone(), |c, l| c.label = l);
    number_duplicate_labels(&mut meters, |m| m.label.clone(), |m, l| m.label = l);

    let image = program.eeprom_image(hw);
    let boot_crc32 = crc32_ieee(&image);
    let (boot_param_ram_offset, boot_param_ram_words) = boot_param_ram(&image);

    EspConfig {
        schema_version: SCHEMA_VERSION,
        generator: GENERATOR,
        project: project.to_string(),
        compiler_mode: compiler_mode.to_string(),
        sample_rate,
        i2c_addr_7bit: i2c_addr,
        i2c_addr_hex: format!("0x{i2c_addr:02X}"),
        safeload,
        memory,
        boot_size: image.len(),
        boot_crc32,
        boot_crc32_hex: format!("0x{boot_crc32:08X}"),
        boot_param_ram_offset,
        boot_param_ram_words,
        controls,
        meters,
    }
}

/// Append ` 1`, ` 2`, … (in order of appearance) to the `label` of entries sharing the exact
/// same label within one table; labels that are already unique are left untouched.
fn number_duplicate_labels<T>(
    items: &mut [T],
    label: impl Fn(&T) -> String,
    set_label: impl Fn(&mut T, String),
) {
    let mut totals: HashMap<String, usize> = HashMap::new();
    for it in items.iter() {
        *totals.entry(label(it)).or_insert(0) += 1;
    }
    let mut seen: HashMap<String, usize> = HashMap::new();
    for it in items.iter_mut() {
        let current = label(it);
        if totals.get(&current).copied().unwrap_or(0) < 2 {
            continue;
        }
        let n = {
            let count = seen.entry(current.clone()).or_insert(0);
            *count += 1;
            *count
        };
        set_label(it, format!("{current} {n}"));
    }
}

/// Render `cfg` as pretty-printed JSON with a trailing newline.
pub fn to_json(cfg: &EspConfig) -> String {
    let mut out = serde_json::to_string_pretty(cfg).expect("EspConfig serializes");
    out.push('\n');
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compile::compile_ic;
    use crate::native::{level_meter::LevelMeter, MeterMode, NativeBlock};
    use crate::schematic::{Boundary, Ic, PinRef};

    fn meter_design() -> (CompiledProgram, u32) {
        let mut ic = Ic::new();
        let input = ic.add_boundary("ICSigma100In", Boundary::In { in_channels: 2 });
        let meter =
            ic.add_native(NativeBlock::LevelMeter(LevelMeter { mode: MeterMode::Rms, ..Default::default() }));
        ic.connect(PinRef { cell: input, pin: 1 }, PinRef { cell: meter, pin: 1 });
        (compile_ic(&ic).expect("DC -> LevelMeter compiles"), meter)
    }

    #[test]
    fn json_has_schema_v1_safeload_registers_and_meter_capture_with_pc_offset_4() {
        let (p, meter_cell) = meter_design();

        // The meter's first Parameter RAM coefficient, as the editor assigns it from `spi_map`.
        let mut start = 0u16;
        let mut first_param = None;
        let mut cells = Vec::new();
        for c in &p.cell_cost {
            if c.cell == meter_cell {
                cells.push(c.cell);
                if let Some((name, addr)) = p.spi_map.get(start as usize) {
                    first_param = Some((name.clone(), *addr));
                }
            }
            start += c.coeffs;
        }
        let (pname, paddr) = first_param.expect("the level meter has coefficients");
        let ram = p.param_ram_words(asm::PARAM_RAM_SIZE as usize);
        let raw = u32::from_be_bytes(ram[paddr as usize]);

        let rb = p
            .readback_points()
            .iter()
            .find(|r| r.cell_id == meter_cell && r.capture.is_some())
            .expect("the level meter exposes a capture point");
        let cap = rb.capture.unwrap();
        let expect_word = rb.capture_word().expect("capture word");
        assert_eq!(
            expect_word,
            ((cap.pc << 2) | u16::from(cap.rs)) & 0x0FFF,
            "capture word = (pc << 2) | rs"
        );
        // The compiler captures the producing accumulator instruction at `producer + 4`.
        let producer = crate::word::Word::decode(p.program[(cap.pc - PC_OFFSET_APPLIED) as usize]);
        assert!(
            matches!(
                producer.reg_dest,
                crate::word::reg_dest::ACCUM0 | crate::word::reg_dest::ACCUM1 | crate::word::reg_dest::ACCUM2
            ),
            "captured PC minus the +4 offset is the accumulator producer"
        );

        let blocks = vec![
            BlockSpec {
                id: "gain".into(),
                label: "Gain".into(),
                block_type: "Native.Gain".into(),
                widget: "slider_db".into(),
                ui_params: vec![UiParam {
                    name: "gain_db".into(),
                    value: -6.0,
                    min: Some(-60.0),
                    max: Some(12.0),
                    unit: Some("dB".into()),
                    options: Vec::new(),
                }],
                params: vec![ParamRef { name: pname, addr: paddr, format: ParamFormat::Q5_23 }],
                cells: Vec::new(),
                meter_mode: None,
            },
            BlockSpec {
                id: "level_meter".into(),
                label: "Level Meter".into(),
                block_type: "Native.LevelMeter".into(),
                widget: "params".into(),
                ui_params: Vec::new(),
                params: Vec::new(),
                cells,
                meter_mode: Some("rms".into()),
            },
        ];
        let cfg = build("test_project", "optimised", 48_000, &p, &HardwareConfig::default(), &blocks);
        let json = to_json(&cfg);

        // Valid JSON, parseable back with the expected schema v1 fields.
        let v: serde_json::Value = serde_json::from_str(&json).expect("valid JSON");
        assert_eq!(v["schema_version"], 1);
        assert_eq!(v["generator"], "BOB-ADAU-DSP");
        assert_eq!(v["project"], "test_project");
        assert_eq!(v["sample_rate"], 48_000);
        assert_eq!(v["i2c_addr_7bit"], 52);
        assert_eq!(v["i2c_addr_hex"], "0x34");
        assert_eq!(
            v["safeload"]["data_regs"],
            serde_json::json!(["0x0810", "0x0811", "0x0812", "0x0813", "0x0814"])
        );
        assert_eq!(
            v["safeload"]["addr_regs"],
            serde_json::json!(["0x0815", "0x0816", "0x0817", "0x0818", "0x0819"])
        );
        assert_eq!(v["safeload"]["core_ctrl_reg"], "0x081C");
        assert_eq!(v["safeload"]["ist_bit"], 5);
        assert_eq!(v["memory"]["program_max"], 1024);
        assert_eq!(v["memory"]["param_max"], 1024);
        assert_eq!(v["memory"]["data_max"], 2048);

        // The Level Meter is exported as a meter only, never as a control.
        let controls = v["controls"].as_array().expect("controls array");
        assert_eq!(controls.len(), 1);
        let c = &controls[0];
        assert_eq!(c["id"], "gain");
        assert_eq!(c["widget"], "slider_db");
        assert_eq!(c["ui_params"][0]["unit"], "dB");
        assert_eq!(c["params"][0]["addr"], paddr);
        assert_eq!(c["params"][0]["addr_hex"], format!("0x{paddr:04X}"));
        assert_eq!(c["params"][0]["format"], "5.23");
        assert_eq!(c["params"][0]["default_raw_hex"], format!("0x{raw:08X}"));

        let m = &v["meters"][0];
        assert_eq!(m["id"], "level_meter_level");
        assert_eq!(m["label"], "Level Meter", "redundant ` level` tag dropped");
        assert_eq!(m["mode"], "rms");
        assert_eq!(m["capture_reg"], "0x081A");
        assert_eq!(m["capture_word"], expect_word);
        assert_eq!(m["capture_word_hex"], format!("0x{expect_word:04X}"));
        assert_eq!(m["format"], "5.19");
        assert_eq!(m["pc_offset_applied"], 4);
        assert_eq!(m["capture_word"].as_u64().unwrap() >> 2, u64::from(cap.pc), "PC includes the +4 offset");
    }

    #[test]
    fn level_meters_are_excluded_from_controls_and_numbered_in_meters() {
        let mut ic = Ic::new();
        let input = ic.add_boundary("ICSigma100In", Boundary::In { in_channels: 2 });
        let m1 = ic.add_native(NativeBlock::LevelMeter(LevelMeter::default()));
        let m2 = ic.add_native(NativeBlock::LevelMeter(LevelMeter::default()));
        ic.connect(PinRef { cell: input, pin: 1 }, PinRef { cell: m1, pin: 1 });
        ic.connect(PinRef { cell: input, pin: 2 }, PinRef { cell: m2, pin: 1 });
        let p = compile_ic(&ic).expect("DC -> 2x LevelMeter compiles");

        let meter_block = |id: &str, cell: u32| BlockSpec {
            id: id.into(),
            label: "Level Meter".into(),
            block_type: "Native.LevelMeter".into(),
            widget: "params".into(),
            ui_params: Vec::new(),
            params: Vec::new(),
            cells: vec![cell],
            meter_mode: Some("rms".into()),
        };
        let gain = |id: &str| BlockSpec {
            id: id.into(),
            label: "Gain".into(),
            block_type: "Native.Gain".into(),
            widget: "slider_db".into(),
            ui_params: Vec::new(),
            params: Vec::new(),
            cells: Vec::new(),
            meter_mode: None,
        };
        let blocks = vec![
            meter_block("level_meter", m1),
            gain("gain"),
            meter_block("level_meter_2", m2),
            gain("gain_2"),
        ];
        let cfg = build("two_meters", "optimised", 48_000, &p, &HardwareConfig::default(), &blocks);
        let v: serde_json::Value = serde_json::from_str(&to_json(&cfg)).expect("valid JSON");

        // Both Level Meters are absent from `controls`; the two Gain cards get numbered labels.
        let controls = v["controls"].as_array().expect("controls array");
        assert_eq!(controls.len(), 2);
        assert!(controls.iter().all(|c| c["block_type"] != "Native.LevelMeter"));
        assert_eq!(controls[0]["label"], "Gain 1");
        assert_eq!(controls[1]["label"], "Gain 2");
        assert_eq!(controls[0]["id"], "gain");
        assert_eq!(controls[1]["id"], "gain_2");

        // Both meters are present, with distinct numbered labels and unique stable ids.
        let meters = v["meters"].as_array().expect("meters array");
        assert_eq!(meters.len(), 2);
        assert_eq!(meters[0]["label"], "Level Meter 1");
        assert_eq!(meters[1]["label"], "Level Meter 2");
        assert_eq!(meters[0]["id"], "level_meter_level");
        assert_eq!(meters[1]["id"], "level_meter_2_level");
        assert_ne!(meters[0]["id"], meters[1]["id"]);
        assert_ne!(meters[0]["capture_word"], meters[1]["capture_word"]);
    }

    #[test]
    fn crc32_ieee_matches_the_standard_check_vector() {
        assert_eq!(crc32_ieee(b"123456789"), 0xCBF4_3926);
        assert_eq!(crc32_ieee(b""), 0);
    }

    #[test]
    fn boot_fields_describe_the_self_boot_image() {
        let (p, _) = meter_design();
        let hw = HardwareConfig::default();
        let image = p.eeprom_image(&hw);
        let cfg = build("boot_meta", "compatible", 48_000, &p, &hw, &[]);

        assert_eq!(cfg.compiler_mode, "compatible");
        assert_eq!(cfg.boot_size, image.len());
        assert_eq!(cfg.boot_crc32, crc32_ieee(&image));
        assert_eq!(cfg.boot_crc32_hex, format!("0x{:08X}", cfg.boot_crc32));
        let blocks = download::decode_blocks_at(&image).unwrap();
        let (offset, block) = blocks
            .iter()
            .find(|(_, b)| b.address == download::addr::PARAM_RAM)
            .expect("the image has a Parameter RAM block");
        assert_eq!(cfg.boot_param_ram_offset, *offset);
        assert_eq!(*offset, 70, "canonical layout: header at 64, data at 70");
        assert_eq!(cfg.boot_param_ram_words, block.data.len() / 4);
        assert_eq!(cfg.boot_param_ram_words, usize::from(p.param_used()).max(1));

        let json = to_json(&cfg);
        let v: serde_json::Value = serde_json::from_str(&json).expect("valid JSON");
        assert_eq!(v["schema_version"], 1);
        assert_eq!(v["compiler_mode"], "compatible");
        assert_eq!(v["boot_size"], image.len());
        assert_eq!(v["boot_crc32"], cfg.boot_crc32);
        assert_eq!(v["boot_crc32_hex"], cfg.boot_crc32_hex);
        assert_eq!(v["boot_param_ram_offset"], cfg.boot_param_ram_offset);
        assert_eq!(v["boot_param_ram_words"], cfg.boot_param_ram_words);
        assert!(json.contains("\"compiler_mode\""));
    }
}
