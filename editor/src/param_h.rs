//! `PARAM.h`: the parameter-RAM addresses of a compiled design as a C header, in the spirit of the
//! `*_PARAM.h` file SigmaStudio exports, so an external controller (an ESP32 driving an APM2 over
//! I2C, say) can tune the DSP's coefficients and poll live meters through the Data Capture registers.
//!
//! One `MOD_<BLOCK>` section per block of the design, each coefficient with its parameter-RAM word
//! address (`_ADDR`, decimal like SigmaStudio) and its default 5.23 value (`_FIXPT`). Each live
//! readback point with a compiler-resolved capture step gets a `<PIN>_CAPTURE_WORD` macro: the
//! 16-bit word to write to the Data Capture register `0x081A`/`0x081B` (`(pc << 2) | rs`, RS=2 =
//! `MAC_out`), read back as a 5.19 value. The addresses depend on the design AND on the compiler
//! mode (Tools ▸ Compiler) — see `docs/internals/OPTIMISER.md` — so the file is exported together
//! with the program it describes.

#![cfg_attr(target_arch = "wasm32", allow(dead_code))]

use super::*;
use sigma100::fixed::Q5_23;
use std::collections::HashSet;
use std::fmt::Write as _;

/// A Latin accented letter's ASCII fold, so titles make readable macro names and comments.
fn fold(c: char) -> Option<char> {
    Some(match c {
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
        'ß' => 's',
        'ù' | 'û' | 'ü' | 'ú' => 'u',
        'Ù' | 'Û' | 'Ü' | 'Ú' => 'U',
        'ÿ' => 'y',
        'Ÿ' => 'Y',
        _ => return None,
    })
}

/// A block's `MOD_<BLOCK>` prefix, SigmaStudio style: ASCII letters and digits only, upper case
/// (`SW vol 1` -> `SWVOL1`).
fn block_ident(text: &str) -> String {
    text.chars()
        .filter_map(|c| {
            let c = fold(c).unwrap_or(c);
            c.is_ascii_alphanumeric().then(|| c.to_ascii_uppercase())
        })
        .collect()
}

/// A coefficient's `_<COEFF>` part: upper case ASCII letters, digits and `_`; anything else
/// becomes `_`.
fn coeff_ident(name: &str) -> String {
    name.chars()
        .map(|c| {
            let c = fold(c).unwrap_or(c);
            if c.is_ascii_alphanumeric() || c == '_' {
                c.to_ascii_uppercase()
            } else {
                '_'
            }
        })
        .collect()
}

/// A 5.23 value for a comment (`1`, `0.5`, `-0.000000119`): 9 decimals trimmed, which tells every
/// 5.23 value in the range apart (the format's step is 2^-23).
fn fmt_value(v: f64) -> String {
    let s = format!("{v:.9}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s.is_empty() || s == "-0" {
        "0".into()
    } else {
        s.to_string()
    }
}

/// One `#define`, the value aligned like SigmaStudio's own header.
fn define(name: &str, value: &str) -> String {
    format!("#define {name:<47} {value}\n")
}

/// A user string as plain ASCII comment text: accented letters folded, other non-ASCII and control
/// characters replaced, and `*/` broken up so the comment can't end early.
fn comment_text(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        let c = if c == ' ' || c.is_ascii_graphic() {
            c
        } else if c.is_whitespace() {
            ' '
        } else {
            fold(c).filter(|c| c.is_ascii_graphic()).unwrap_or('?')
        };
        out.push(c);
    }
    out.trim().replace("*/", "* /")
}

/// `base`, or `base_<node id>` when another block already took it (then `_<k>` if that is taken
/// too), so two blocks with the same title still get distinct `MOD_<BLOCK>` macros.
fn unique(used: &mut HashSet<String>, base: String, node_id: Option<u32>) -> String {
    if used.insert(base.clone()) {
        return base;
    }
    let first = match node_id {
        Some(id) => format!("{base}_{id}"),
        None => base.clone(),
    };
    if used.insert(first.clone()) {
        return first;
    }
    let stem = match node_id {
        Some(id) => format!("{base}_{id}"),
        None => base,
    };
    let mut k = 2u32;
    loop {
        let s = format!("{stem}_{k}");
        if used.insert(s.clone()) {
            return s;
        }
        k += 1;
    }
}

/// One parameter of a block: its macro name, parameter-RAM word address and stored 5.23 word.
struct Param {
    ident: String,
    addr: u16,
    word: [u8; 4],
}

/// One live-readback point of a block: its macro tag and Data Capture register word.
struct Capture {
    ident: String,
    pin: u16,
    pc: u16,
    rs: u8,
    word: u16,
}

/// The parameters of one block: a node of the design (all its cells merged) or an internal cell.
struct Group {
    /// Owning node index; `None` for an internal cell (`cell` then tells them apart).
    owner: Option<usize>,
    cell: u32,
    params: Vec<Param>,
    captures: Vec<Capture>,
}

/// Index of the group for `(owner, cell)`, creating it when first seen.
fn group_index(groups: &mut Vec<Group>, owner: Option<usize>, cell: u32) -> usize {
    if let Some(i) = groups.iter().position(|g| g.owner == owner && (owner.is_some() || g.cell == cell)) {
        return i;
    }
    groups.push(Group { owner, cell, params: Vec::new(), captures: Vec::new() });
    groups.len() - 1
}

impl App {
    /// Render `PARAM.h` for compiled program `p`: every block of the design with the parameter-RAM
    /// address and default 5.23 value of each of its coefficients. ASCII only and deterministic
    /// (no timestamp), so re-exporting an unchanged design gives the same file.
    pub(crate) fn param_h(&self, p: &compile::CompiledProgram) -> String {
        // Cell id -> its coeff words `[start, end)` and owning node: each cell's coefficients are
        // allocated contiguously, in `cell_cost` order (see `CompiledProgram::spi_map`).
        let mut cells = Vec::new(); // (cell, owner, start, end)
        let mut start = 0u16;
        for c in &p.cell_cost {
            let end = start + c.coeffs;
            cells.push((c.cell, self.node_of_cell(c.cell), start, end));
            start = end;
        }
        let ram = p.param_ram_words(1024);
        // One block per node, internal cells one each, in the order their first parameter appears.
        let mut groups: Vec<Group> = Vec::new();
        for (name, addr) in &p.spi_map {
            let (owner, cell) = match cells.iter().find(|&&(_, _, s, e)| *addr >= s && *addr < e) {
                Some(&(cell, owner, _, _)) => (owner, cell),
                // Not in any cell's range (shouldn't happen): a block of its own, still listed.
                None => (None, u32::MAX),
            };
            let gi = group_index(&mut groups, owner, cell);
            let word = ram.get(*addr as usize).copied().unwrap_or([0; 4]);
            groups[gi].params.push(Param { ident: coeff_ident(name), addr: *addr, word });
        }
        // Live readback points become Data Capture macros. A block with no coefficients (e.g. a
        // ReadBackAlg tap) still gets its own section.
        for rb in p.readback_points() {
            let Some(cap) = rb.capture else { continue };
            let (owner, cell) = match cells.iter().find(|&&(c, _, _, _)| c == rb.cell_id) {
                Some(&(c, owner, _, _)) => (owner, c),
                None => (None, rb.cell_id),
            };
            let gi = group_index(&mut groups, owner, cell);
            let tag = rb.label.rsplit_once(' ').map_or(rb.label.as_str(), |(_, t)| t);
            groups[gi].captures.push(Capture {
                ident: coeff_ident(tag),
                pin: rb.pin,
                pc: cap.pc,
                rs: cap.rs,
                word: cap.word(),
            });
        }

        let mode = match self.compiler {
            CompilerMode::Optimised => "Optimised (this editor's own parameter addresses)",
            CompilerMode::Compatible => "Compatible (SigmaStudio's parameter addresses)",
        };
        let mut out = String::new();
        let _ = writeln!(out, "/* PARAM.h - BOB-ADAU-DSP block parameter addresses (generated, do not edit)");
        let _ = writeln!(out, " *");
        let _ = writeln!(out, " * Design:   {}", comment_text(&self.doc_name()));
        let _ = writeln!(out, " * Compiler: {mode}");
        let _ = writeln!(out, " * Parameter RAM: {} of 1024 words used", p.coeff_used);
        let _ = writeln!(out, " *");
        let _ = writeln!(out, " * One MOD_<BLOCK> section per block of the design:");
        let _ = writeln!(out, " *   MOD_<BLOCK>_COUNT           parameters in the block");
        let _ = writeln!(
            out,
            " *   MOD_<BLOCK>_<COEFF>_ADDR    parameter-RAM word address (decimal, like SigmaStudio)"
        );
        let _ = writeln!(
            out,
            " *   MOD_<BLOCK>_<COEFF>_FIXPT   default value: 5.23 fixed point in a 4-byte word"
        );
        let _ = writeln!(out, " *                               (1.0 = 0x00800000, -1.0 = 0x0F800000)");
        let _ = writeln!(
            out,
            " *   MOD_<BLOCK>_<PIN>_CAPTURE_WORD  Data Capture word for a live readback point:"
        );
        let _ = writeln!(
            out,
            " *                               write it (2 bytes, big-endian) to ADAU1701_CAPTURE0_ADDR"
        );
        let _ = writeln!(
            out,
            " *                               or ADAU1701_CAPTURE1_ADDR, then read back 3 bytes, 5.19"
        );
        let _ = writeln!(out, " *                               fixed point (the 5.23 word >> 4).");
        let _ = writeln!(out, " *");
        let _ = writeln!(
            out,
            " * Writing parameter N over I2C to the ADAU1701 (7-bit address ADAU1701_I2C_ADDR):"
        );
        let _ = writeln!(
            out,
            " *   send ADAU1701_PARAM_RAM_ADDR + N as a 16-bit big-endian sub-address, then the"
        );
        let _ = writeln!(
            out,
            " *   4-byte big-endian value (param_5_23() below converts a real value to it). The DSP"
        );
        let _ = writeln!(
            out,
            " *   auto-increments, so consecutive addresses can go out in one write. A direct write"
        );
        let _ = writeln!(
            out,
            " *   like this is for setup and slow controls; the Editor's Live mode uses the DSP's"
        );
        let _ = writeln!(out, " *   SafeLoad (click-free updates) instead.");
        let _ = writeln!(out, " *");
        let _ = writeln!(
            out,
            " * The addresses depend on the design AND on the compiler mode (Tools > Compiler): a"
        );
        let _ = writeln!(
            out,
            " * program flashed from one mode does not match the other. Export this file together"
        );
        let _ =
            writeln!(out, " * with the program it describes (File > Export) and re-export after any change.");
        let _ = writeln!(out, " */");
        let _ = writeln!(out, "#ifndef BOB_ADAU_DSP_PARAM_H");
        let _ = writeln!(out, "#define BOB_ADAU_DSP_PARAM_H");
        let _ = writeln!(out);
        let _ = writeln!(out, "#include <stdint.h>");
        let _ = writeln!(out);
        let _ = writeln!(
            out,
            "/* Control-port map (16-bit sub-addresses, sent big-endian after the I2C address). */"
        );
        let base_regs: [(&str, String); 4] = [
            ("ADAU1701_I2C_ADDR", format!("0x{:02X}U", sigma100::usbi::UsbiConfig::default().i2c_addr_dsp)),
            ("ADAU1701_PARAM_RAM_ADDR", format!("0x{:04X}U", sigma100::download::addr::PARAM_RAM)),
            ("ADAU1701_PROGRAM_RAM_ADDR", format!("0x{:04X}U", sigma100::download::addr::PROGRAM_RAM)),
            ("ADAU1701_REGISTERS_ADDR", format!("0x{:04X}U", sigma100::download::addr::REGISTERS)),
        ];
        for (name, value) in &base_regs {
            let _ = write!(out, "{}", define(name, value));
        }
        let slots = sigma100::safeload::SLOTS as u16;
        for i in 0..slots {
            let _ = write!(
                out,
                "{}",
                define(
                    &format!("ADAU1701_SAFELOAD_DATA{i}_ADDR"),
                    &format!("0x{:04X}U", sigma100::safeload::DATA_REG + i),
                )
            );
        }
        for i in 0..slots {
            let _ = write!(
                out,
                "{}",
                define(
                    &format!("ADAU1701_SAFELOAD_ADDR{i}_ADDR"),
                    &format!("0x{:04X}U", sigma100::safeload::ADDR_REG + i),
                )
            );
        }
        let tail_regs: [(&str, String); 5] = [
            ("ADAU1701_SAFELOAD_MAX_SLOTS", format!("{slots}U")),
            ("ADAU1701_CAPTURE0_ADDR", format!("0x{:04X}U", sigma100::compile::CAPTURE0_ADDR)),
            ("ADAU1701_CAPTURE1_ADDR", format!("0x{:04X}U", sigma100::compile::CAPTURE1_ADDR)),
            ("ADAU1701_CORE_CTRL_ADDR", format!("0x{:04X}U", sigma100::safeload::CORE_REG)),
            ("ADAU1701_CORE_IST_MASK", format!("0x{:04X}U", sigma100::safeload::IST)),
        ];
        for (name, value) in &tail_regs {
            let _ = write!(out, "{}", define(name, value));
        }
        let _ = writeln!(out);
        let _ =
            writeln!(out, "/* Real value -> 5.23 fixed-point word (28-bit signed, 1.0 -> 0x00800000). */");
        // Marked unused where the compiler supports it, so the header is warning-free even as a
        // standalone translation unit or when no macro happens to call the helper.
        let _ = writeln!(out, "#if defined(__GNUC__) || defined(__clang__)");
        let _ = writeln!(out, "__attribute__((unused))");
        let _ = writeln!(out, "#endif");
        let _ = writeln!(out, "static inline uint32_t param_5_23(double x)");
        let _ = writeln!(out, "{{");
        let _ = writeln!(out, "    double scaled = x * 8388608.0; /* 2^23 */");
        let _ = writeln!(out, "    if (scaled > 134217727.0) scaled = 134217727.0;   /* 2^27 - 1 */");
        let _ = writeln!(out, "    if (scaled < -134217728.0) scaled = -134217728.0; /* -2^27 */");
        let _ = writeln!(out, "    int64_t v = (int64_t)(scaled + (scaled < 0.0 ? -0.5 : 0.5));");
        let _ = writeln!(out, "    return (uint32_t)v & 0x0FFFFFFFu;");
        let _ = writeln!(out, "}}");

        let mut used_blocks: HashSet<String> = HashSet::new();
        for g in &groups {
            let n = g.params.len();
            let plural = if n == 1 { "" } else { "s" };
            let ncap = g.captures.len();
            let cap_note = if ncap == 0 {
                String::new()
            } else {
                format!(", {ncap} capture point{}", if ncap == 1 { "" } else { "s" })
            };
            let (base, header) = match g.owner {
                Some(i) => {
                    let node = &self.nodes[i];
                    let class = match &node.kind {
                        Kind::Cell(c) => c.strip_prefix(sigma100::native::PREFIX).unwrap_or(c).to_string(),
                        Kind::In { .. } => "Input".to_string(),
                        Kind::Out { .. } => "Output".to_string(),
                        _ => String::new(),
                    };
                    let title = comment_text(&node.title());
                    let mut base = block_ident(&node.title());
                    if base.is_empty() {
                        base = format!("NODE{}", node.id);
                    }
                    let header = if class.is_empty() {
                        format!("\"{title}\" (#{}) - {n} parameter{plural}{cap_note}", node.id)
                    } else {
                        format!("\"{title}\" (#{}) - {class} - {n} parameter{plural}{cap_note}", node.id)
                    };
                    (base, header)
                }
                None if g.cell == u32::MAX => (
                    "UNASSIGNED".to_string(),
                    format!("parameters of no cell - {n} parameter{plural}{cap_note}"),
                ),
                None => (
                    format!("INTERNAL{}", g.cell),
                    format!(
                        "internal cell {} (not a block of the design) - {n} parameter{plural}{cap_note}",
                        g.cell
                    ),
                ),
            };
            let node_id = g.owner.map(|i| self.nodes[i].id);
            let ident = unique(&mut used_blocks, base, node_id);
            let _ = writeln!(out);
            let _ = writeln!(out, "/* {header} */");
            let _ = write!(out, "{}", define(&format!("MOD_{ident}_COUNT"), &n.to_string()));
            let mut used_coeffs: HashSet<String> = HashSet::new();
            for prm in &g.params {
                let coeff = if prm.ident.is_empty() { format!("P{}", prm.addr) } else { prm.ident.clone() };
                let mut c = coeff.clone();
                let mut k = 0u32;
                while !used_coeffs.insert(c.clone()) {
                    k += 1;
                    c = if k == 1 {
                        format!("{coeff}_{}", prm.addr)
                    } else {
                        format!("{coeff}_{}_{k}", prm.addr)
                    };
                }
                let value = Q5_23::from_be_bytes(prm.word).to_f64();
                let hex = u32::from_be_bytes(prm.word);
                let _ = write!(out, "{}", define(&format!("MOD_{ident}_{c}_ADDR"), &prm.addr.to_string()));
                let _ = write!(
                    out,
                    "{}",
                    define(
                        &format!("MOD_{ident}_{c}_FIXPT"),
                        &format!("0x{hex:08X}  /* {} */", fmt_value(value)),
                    )
                );
            }
            let mut used_captures: HashSet<String> = HashSet::new();
            for cap in &g.captures {
                let base = if cap.ident.is_empty() { format!("PIN{}", cap.pin) } else { cap.ident.clone() };
                let mut tag = base.clone();
                let mut k = 0u32;
                while !used_captures.insert(tag.clone()) {
                    k += 1;
                    tag = if k == 1 {
                        format!("{base}_{}", cap.pin)
                    } else {
                        format!("{base}_{}_{k}", cap.pin)
                    };
                }
                let _ = write!(
                    out,
                    "{}",
                    define(
                        &format!("MOD_{ident}_{tag}_CAPTURE_WORD"),
                        &format!("0x{:04X}U /* PC={}, RS={}, format 5.19 */", cap.word, cap.pc, cap.rs),
                    )
                );
            }
        }
        let _ = writeln!(out);
        let _ = writeln!(out, "#endif /* BOB_ADAU_DSP_PARAM_H */");
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn test_config_dir(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("adau-editor-{tag}-{}", std::process::id()));
        std::env::set_var("XDG_CONFIG_HOME", &dir);
        dir
    }

    #[test]
    fn names_become_c_identifiers() {
        assert_eq!(block_ident("SW vol 1"), "SWVOL1");
        assert_eq!(block_ident("2-Way Crossover (2x prec.)"), "2WAYCROSSOVER2XPREC");
        assert_eq!(block_ident("Égaliseur aigu"), "EGALISEURAIGU");
        assert_eq!(block_ident("!!!"), "");
        assert_eq!(coeff_ident("EQ1_band1_b0"), "EQ1_BAND1_B0");
        assert_eq!(coeff_ident("ExtSWGainDB1step_5"), "EXTSWGAINDB1STEP_5");
        assert_eq!(coeff_ident("a.b c"), "A_B_C");
        assert_eq!(fmt_value(1.0), "1");
        assert_eq!(fmt_value(-0.5), "-0.5");
        assert_eq!(fmt_value(-0.0), "0");
        assert_eq!(comment_text("Tab\there */ end"), "Tab here * / end");
    }

    #[test]
    fn the_header_lists_every_parameter_with_its_address_and_value() {
        let cfg = test_config_dir("param-h");
        for k in [1usize, 2] {
            for mode in [CompilerMode::Optimised, CompilerMode::Compatible] {
                let mut app = App::new();
                app.open_example(k);
                app.compiler = mode;
                app.compile();
                let p = app.last.clone().expect("example compiles");
                let h = app.param_h(&p);
                assert!(h.is_ascii(), "example {k} {mode:?}: PARAM.h must be plain ASCII");
                assert!(h.starts_with("/* PARAM.h"));
                assert!(h.contains("#ifndef BOB_ADAU_DSP_PARAM_H\n#define BOB_ADAU_DSP_PARAM_H\n"));
                assert!(h.trim_end().ends_with("#endif /* BOB_ADAU_DSP_PARAM_H */"));
                assert_eq!(h, app.param_h(&p), "example {k} {mode:?}: two renders differ");

                // Every #define once, in `name value` pairs (the FIXPT value's comment is ignored);
                // the include guard has no value.
                let mut defs: Vec<(String, String)> = Vec::new();
                for line in h.lines().filter_map(|l| l.strip_prefix("#define ")) {
                    if line.trim() == "BOB_ADAU_DSP_PARAM_H" {
                        continue;
                    }
                    let mut it = line.split_whitespace();
                    let (Some(name), Some(value)) = (it.next(), it.next()) else {
                        panic!("example {k} {mode:?}: malformed #define line: {line}");
                    };
                    defs.push((name.to_string(), value.to_string()));
                }
                let mut names: HashSet<&str> = HashSet::new();
                for (name, _) in &defs {
                    assert!(names.insert(name), "example {k} {mode:?}: duplicate macro {name}");
                }
                let value_of: HashMap<&str, &str> =
                    defs.iter().map(|(n, v)| (n.as_str(), v.as_str())).collect();

                let ram = p.param_ram_words(1024);
                let mut addrs = Vec::new();
                let mut total = 0u32;
                for (name, value) in &defs {
                    if !name.starts_with("MOD_") {
                        // Only the control-port map is outside the MOD_ sections.
                        let map = [
                            "ADAU1701_I2C_ADDR",
                            "ADAU1701_PARAM_RAM_ADDR",
                            "ADAU1701_PROGRAM_RAM_ADDR",
                            "ADAU1701_REGISTERS_ADDR",
                            "ADAU1701_SAFELOAD_DATA0_ADDR",
                            "ADAU1701_SAFELOAD_DATA1_ADDR",
                            "ADAU1701_SAFELOAD_DATA2_ADDR",
                            "ADAU1701_SAFELOAD_DATA3_ADDR",
                            "ADAU1701_SAFELOAD_DATA4_ADDR",
                            "ADAU1701_SAFELOAD_ADDR0_ADDR",
                            "ADAU1701_SAFELOAD_ADDR1_ADDR",
                            "ADAU1701_SAFELOAD_ADDR2_ADDR",
                            "ADAU1701_SAFELOAD_ADDR3_ADDR",
                            "ADAU1701_SAFELOAD_ADDR4_ADDR",
                            "ADAU1701_SAFELOAD_MAX_SLOTS",
                            "ADAU1701_CAPTURE0_ADDR",
                            "ADAU1701_CAPTURE1_ADDR",
                            "ADAU1701_CORE_CTRL_ADDR",
                            "ADAU1701_CORE_IST_MASK",
                        ];
                        assert!(map.contains(&name.as_str()), "example {k} {mode:?}: unexpected {name}");
                        continue;
                    }
                    if name.ends_with("_COUNT") {
                        total += value.parse::<u32>().unwrap();
                    } else if let Some(stem) = name.strip_suffix("_ADDR") {
                        let addr = value.parse::<u16>().unwrap();
                        addrs.push(addr);
                        let fixpt = value_of.get(format!("{stem}_FIXPT").as_str()).unwrap_or_else(|| {
                            panic!("example {k} {mode:?}: {stem}_ADDR has no {stem}_FIXPT")
                        });
                        let word = ram[addr as usize];
                        assert_eq!(
                            *fixpt,
                            format!("0x{:08X}", u32::from_be_bytes(word)),
                            "example {k} {mode:?}: {stem}_FIXPT is not the RAM word at {addr}"
                        );
                    } else if let Some(stem) = name.strip_suffix("_FIXPT") {
                        assert!(
                            value_of.contains_key(format!("{stem}_ADDR").as_str()),
                            "example {k} {mode:?}: {} has no _ADDR",
                            name
                        );
                    } else if name.ends_with("_CAPTURE_WORD") {
                        assert!(
                            value.starts_with("0x") && value.ends_with('U'),
                            "example {k} {mode:?}: bad capture word {name} = {value}"
                        );
                    }
                }
                // Exactly the compiled program's parameters, each with its weight in a block.
                let mut want: Vec<u16> = p.spi_map.iter().map(|&(_, a)| a).collect();
                want.sort_unstable();
                addrs.sort_unstable();
                assert_eq!(addrs, want, "example {k} {mode:?}: addresses differ from spi_map");
                assert_eq!(total as usize, p.spi_map.len(), "example {k} {mode:?}: _COUNT sum");
                // The design's own blocks are named after them, and every parameter is listed:
                // each spi_map name shows up as the tail of a macro (the examples have no clash).
                for (name, addr) in &p.spi_map {
                    let tail = format!("_{}_ADDR", coeff_ident(name));
                    let found = defs.iter().any(|(n, v)| n.ends_with(&tail) && v == &addr.to_string());
                    assert!(found, "example {k} {mode:?}: {name} ({addr}) missing from PARAM.h");
                }
            }
        }
        let _ = std::fs::remove_dir_all(cfg);
    }

    #[test]
    fn a_block_section_names_the_block_and_its_coefficients() {
        let cfg = test_config_dir("param-h-names");
        let mut app = App::new();
        app.open_example(2);
        app.compile();
        let p = app.last.clone().unwrap();
        let h = app.param_h(&p);
        assert!(h.contains("Design:   Untitled"));
        assert!(h.contains("Compiler: Optimised (this editor's own parameter addresses)"));
        assert!(h.contains("/* \"Sub level\" (#5) - ExtSWGainDB - 1 parameter */"), "{h}");
        assert!(h.contains("#define MOD_SUBLEVEL_COUNT"));
        let line = h
            .lines()
            .find(|l| l.starts_with("#define MOD_SUBLEVEL_EXTSWGAINDB1STEP_5_ADDR"))
            .expect("Sub level address macro");
        assert_eq!(line.split_whitespace().nth(2), Some("23"));
        assert!(h.contains("#define MOD_SUBLEVEL_EXTSWGAINDB1STEP_5_FIXPT"));
        let _ = std::fs::remove_dir_all(cfg);
    }

    #[test]
    fn the_export_writes_param_h_alongside_the_other_files() {
        let cfg = test_config_dir("param-h-export");
        let dir = std::env::temp_dir().join(format!("adau-editor-param-h-out-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut app = App::new();
        app.open_example(2);
        app.export_to(dir.clone());
        let files = ["program_data.dat", "spi_map.dat", "adau_boot.bin", "PARAM.h"];
        for f in files {
            assert!(dir.join(f).is_file(), "{f} not written");
        }
        let param = std::fs::read_to_string(dir.join("PARAM.h")).unwrap();
        assert!(param.contains("#define MOD_"));
        assert!(param.contains("_ADDR"));
        let param_ram = param.lines().any(|l| {
            let mut it = l.split_whitespace();
            it.next() == Some("#define")
                && it.next() == Some("ADAU1701_PARAM_RAM_ADDR")
                && it.next() == Some("0x0000U")
        });
        assert!(param_ram, "control-port map missing from PARAM.h");
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(cfg);
    }

    #[test]
    fn same_title_blocks_get_distinct_macros() {
        let mut used = HashSet::new();
        assert_eq!(unique(&mut used, "LIMITER".into(), Some(7)), "LIMITER");
        assert_eq!(unique(&mut used, "LIMITER".into(), Some(9)), "LIMITER_9");
        assert_eq!(unique(&mut used, "LIMITER".into(), Some(9)), "LIMITER_9_2");
    }

    #[test]
    fn the_header_defines_the_control_port_constants() {
        let cfg = test_config_dir("param-h-consts");
        let mut app = App::new();
        app.open_example(2);
        app.compile();
        let p = app.last.clone().unwrap();
        let h = app.param_h(&p);
        let want = [
            ("ADAU1701_I2C_ADDR", "0x34U"),
            ("ADAU1701_PARAM_RAM_ADDR", "0x0000U"),
            ("ADAU1701_PROGRAM_RAM_ADDR", "0x0400U"),
            ("ADAU1701_REGISTERS_ADDR", "0x0800U"),
            ("ADAU1701_SAFELOAD_DATA0_ADDR", "0x0810U"),
            ("ADAU1701_SAFELOAD_DATA1_ADDR", "0x0811U"),
            ("ADAU1701_SAFELOAD_DATA2_ADDR", "0x0812U"),
            ("ADAU1701_SAFELOAD_DATA3_ADDR", "0x0813U"),
            ("ADAU1701_SAFELOAD_DATA4_ADDR", "0x0814U"),
            ("ADAU1701_SAFELOAD_ADDR0_ADDR", "0x0815U"),
            ("ADAU1701_SAFELOAD_ADDR1_ADDR", "0x0816U"),
            ("ADAU1701_SAFELOAD_ADDR2_ADDR", "0x0817U"),
            ("ADAU1701_SAFELOAD_ADDR3_ADDR", "0x0818U"),
            ("ADAU1701_SAFELOAD_ADDR4_ADDR", "0x0819U"),
            ("ADAU1701_SAFELOAD_MAX_SLOTS", "5U"),
            ("ADAU1701_CAPTURE0_ADDR", "0x081AU"),
            ("ADAU1701_CAPTURE1_ADDR", "0x081BU"),
            ("ADAU1701_CORE_CTRL_ADDR", "0x081CU"),
            ("ADAU1701_CORE_IST_MASK", "0x0020U"),
        ];
        for (name, value) in want {
            let line = h
                .lines()
                .find(|l| l.starts_with(&format!("#define {name} ")))
                .unwrap_or_else(|| panic!("{name} missing from PARAM.h"));
            assert_eq!(line.split_whitespace().nth(2), Some(value), "{name}: {line}");
        }
        let _ = std::fs::remove_dir_all(cfg);
    }

    #[test]
    fn a_readback_only_block_gets_a_capture_word_macro() {
        let cfg = test_config_dir("param-h-capture");
        let mut app = App::new();
        app.reset_document();
        app.add_node_at(Kind::Cell("DCInpAlg".into()), Pos2::new(0.0, 0.0));
        app.add_node_at(Kind::Cell("ReadBackAlg".into()), Pos2::new(150.0, 0.0));
        app.add_node_at(Kind::Out { digout: 8 }, Pos2::new(300.0, 0.0));
        app.nodes[0].params = vec![0.5];
        let wire = |from: PinAddr, to: PinAddr| Wire { from, to, elbow: true, bend: None, route: Vec::new() };
        app.wires = vec![wire((0, 0), (1, 0)), wire((1, 0), (2, 0))];
        app.compile();
        let p = app.last.clone().expect("minimal DC -> ReadBack design compiles");
        let h = app.param_h(&p);
        let block = block_ident(&app.nodes[1].title());
        let name = format!("MOD_{block}_READBACK_CAPTURE_WORD");
        let line = h
            .lines()
            .find(|l| l.starts_with(&format!("#define {name} ")))
            .unwrap_or_else(|| panic!("{name} missing from PARAM.h:\n{h}"));
        let mut it = line.split_whitespace();
        assert_eq!(it.next(), Some("#define"));
        assert_eq!(it.next(), Some(name.as_str()));
        assert_eq!(it.next(), Some("0x001EU"));
        assert!(line.contains("/* PC=7, RS=2, format 5.19 */"), "{line}");
        // A ReadBackAlg has no coefficients, yet its block still gets a section with _COUNT 0.
        assert!(h.contains(&format!("#define MOD_{block}_COUNT")), "{h}");
        assert!(h.contains("ReadBackAlg"), "{h}");
        let _ = std::fs::remove_dir_all(cfg);
    }

    #[test]
    fn a_native_level_meter_gets_a_capture_word_and_compiles_in_cpp17() {
        let cfg = test_config_dir("param-h-levelmeter");
        let mut app = App::new();
        app.reset_document();
        app.add_node_at(Kind::Cell("DCInpAlg".into()), Pos2::new(0.0, 0.0));
        app.add_node_at(Kind::Cell(sigma100::native::level_meter::CLASS.into()), Pos2::new(150.0, 0.0));
        app.nodes[0].params = vec![0.5];
        let wire = |from: PinAddr, to: PinAddr| Wire { from, to, elbow: true, bend: None, route: Vec::new() };
        app.wires = vec![wire((0, 0), (1, 0))];
        app.compile();
        let p = app.last.clone().expect("DC -> LevelMeter design compiles");
        assert_eq!((app.nodes[1].ins, app.nodes[1].outs), (1, 0), "a level meter has no audio output");
        let h = app.param_h(&p);
        let line = h
            .lines()
            .find(|l| l.starts_with("#define MOD_LEVELMETER_LEVEL_CAPTURE_WORD "))
            .unwrap_or_else(|| panic!("MOD_LEVELMETER_LEVEL_CAPTURE_WORD missing from PARAM.h:\n{h}"));
        assert!(line.contains("0x") && line.contains("U /* PC="), "{line}");
        assert!(h.contains("\"Level Meter\" (#"), "{h}");
        assert!(h.contains("#define MOD_LEVELMETER_COUNT"), "{h}");
        assert!(h.is_ascii(), "PARAM.h must be plain ASCII");

        // The header is valid C++17: a translation unit that includes it compiles clean under
        // `clang++ -x c++ -std=c++17 -Wall -Wextra -Werror -pedantic`.
        let dir = std::env::temp_dir().join(format!("adau-editor-param-h-cpp-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("PARAM.h"), &h).unwrap();
        let src = dir.join("check.cpp");
        std::fs::write(
            &src,
            "#include \"PARAM.h\"\n\
             #include <stdint.h>\n\
             uint32_t level_meter_capture(void)\n\
             {\n\
                 return (MOD_LEVELMETER_LEVEL_CAPTURE_WORD & 0xFFFFU) | (MOD_LEVELMETER_COUNT << 16);\n\
             }\n",
        )
        .unwrap();
        let obj = dir.join("check.o");
        let out = std::process::Command::new("clang++")
            .args(["-x", "c++", "-std=c++17", "-Wall", "-Wextra", "-Werror", "-pedantic", "-c"])
            .arg(&src)
            .arg("-o")
            .arg(&obj)
            .output()
            .expect("clang++ runs");
        assert!(
            out.status.success(),
            "PARAM.h does not compile in C++17:\n{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(cfg);
    }

    #[test]
    fn every_readback_capture_point_is_listed_with_its_program_step() {
        let cfg = test_config_dir("param-h-captures");
        let mut app = App::new();
        app.open_example(2);
        app.compile();
        let p = app.last.clone().expect("example compiles");
        let h = app.param_h(&p);
        let mut want = 0usize;
        for rb in p.readback_points() {
            let Some(cap) = rb.capture else { continue };
            want += 1;
            let value = format!("0x{:04X}U", cap.word());
            let comment = format!("/* PC={}, RS={}, format 5.19 */", cap.pc, cap.rs);
            let tag = coeff_ident(rb.label.rsplit_once(' ').map_or("", |(_, t)| t));
            let found = h.lines().any(|l| {
                l.starts_with("#define MOD_")
                    && l.contains(&format!("_{tag}_CAPTURE_WORD "))
                    && l.contains(&value)
                    && l.contains(&comment)
            });
            assert!(found, "capture of {:?} ({value}) missing from PARAM.h:\n{h}", rb.label);
        }
        assert!(want > 0, "example 2 has an aux-ADC readback point");
        let listed =
            h.lines().filter(|l| l.starts_with("#define MOD_") && l.contains("_CAPTURE_WORD ")).count();
        assert_eq!(listed, want, "every capture point gets exactly one macro");
        let _ = std::fs::remove_dir_all(cfg);
    }
}
