//! App glue for project documents: File menu, open/save, `.dat` + EEPROM export, unsaved-changes
//! handling.

#![cfg_attr(target_arch = "wasm32", allow(dead_code))]

use super::*;

/// A document-level action that replaces (or closes) the current document, so it may first need a
/// "save changes?" confirmation.
#[derive(Clone, Debug)]
pub(crate) enum DocAction {
    New,
    /// Open a project: `None` = ask with a file dialog.
    Open(Option<std::path::PathBuf>),
    /// Open built-in example `k` (`demos::EXAMPLES`) as an untitled document.
    Example(usize),
    Quit,
}

/// What a main-window file dialog was opened for (see [`App::ask_path`]).
pub(crate) enum FileFor {
    Open,
    Import,
    /// Save As; then run the document action that asked to save first (New, Open, Quit…).
    SaveAs {
        then: Option<DocAction>,
    },
    Export,
    Render,
    Pdf,
    Esp,
}

/// State of the in-app "name the project" popup (double-click on `Untitled` in the top bar).
#[derive(Clone, Debug)]
pub(crate) struct NamePrompt {
    /// Name typed so far (without the `.adauproj` extension).
    pub name: String,
    /// Set when `<name>.adauproj` already exists: the popup asks to overwrite before writing.
    pub overwrite: bool,
    /// Request keyboard focus on the text field at the next frame (once).
    pub focus: bool,
}

/// Result of confirming the project naming popup (see [`App::name_project_into`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum NameOutcome {
    /// Empty name, `.`/`..`, or forbidden characters (`/`, `\`, `:`): the popup stays open.
    Invalid,
    /// `<name>.adauproj` already exists: the popup switches to the overwrite prompt.
    Exists,
    /// Saved (downloaded in the browser).
    Saved,
}

/// Clean a project name typed in the naming popup: trimmed, without a trailing `.adauproj`.
/// `None` when empty, `.`/`..`, or containing `/`, `\` or `:`.
pub(crate) fn clean_project_name(raw: &str) -> Option<String> {
    let s = raw.trim();
    let ext = format!(".{}", project::EXTENSION);
    let s = if s.to_ascii_lowercase().ends_with(&ext) { &s[..s.len() - ext.len()] } else { s };
    if s.is_empty() || s == "." || s == ".." || s.contains(['/', '\\', ':']) {
        return None;
    }
    Some(s.to_string())
}

pub(crate) const SC_NEW: egui::KeyboardShortcut =
    egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, egui::Key::N);
pub(crate) const SC_OPEN: egui::KeyboardShortcut =
    egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, egui::Key::O);
pub(crate) const SC_SAVE: egui::KeyboardShortcut =
    egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, egui::Key::S);
pub(crate) const SC_SAVE_AS: egui::KeyboardShortcut =
    egui::KeyboardShortcut::new(egui::Modifiers::COMMAND.plus(egui::Modifiers::SHIFT), egui::Key::S);

/// Rebuild an editor node from its document form; derived state (pins, width) is recomputed.
pub(crate) fn node_from_doc(mut d: project::NodeDoc) -> Node {
    use project::KindDoc;
    fold_mux_doc(&mut d);
    let mut native = d.native.take();
    let size = d.size;
    let kind = match d.kind {
        KindDoc::Input => Kind::In { mode: InMode::I2s },
        KindDoc::Output { digout } => Kind::Out { digout },
        KindDoc::Cell { mut class } => {
            crate::native::migrate_merged_block(&mut class, &mut native);
            Kind::Cell(class)
        }
        KindDoc::Group => Kind::Group,
        KindDoc::PortIn { slot } => Kind::PortIn { slot },
        KindDoc::PortOut { slot } => Kind::PortOut { slot },
    };
    // A file can attach any design to any node (hand edits, corruption). Keep a design only where
    // the class uses one and seed the default a freshly placed node would get where it's missing,
    // so the class-specific editors can rely on it. Likewise clamp the repeat count to the class's
    // range: anything outside it can only come from a bad file.
    let class = match &kind {
        Kind::Cell(c) => c.as_str(),
        _ => "",
    };
    let cell = matches!(kind, Kind::Cell(_));
    let is_group = matches!(kind, Kind::Group);
    let mux = cell && is_index_mux(class);
    let xover = (cell && is_crossover(class))
        .then(|| d.crossover.unwrap_or_else(|| CrossoverDesign::new(is_three_way(class))));
    let eq = (cell && is_eq(class)).then(|| d.eq.unwrap_or_else(|| EqDesign::new(eq_band_count(class))));
    let fo = (cell && is_first_order(class)).then(|| {
        d.first_order
            .filter(|f| f.freq_hz.is_finite() && f.freq_hz > 0.0 && f.gain_db.is_finite())
            .unwrap_or_else(FoDesign::new)
    });
    let mbeq = (cell && is_multiband_eq(class)).then(|| d.multiband_eq.unwrap_or_else(|| EqDesign::new(3)));
    let lim = (cell && is_limiter(class)).then(|| d.limiter.unwrap_or_else(LimiterDesign::new));
    let repeat = match grow_info(class) {
        Some(r) if cell && !is_multiband_eq(class) => d.repeat.clamp(r.min, r.max),
        // A crossover's channel count (0 = mono); a file without one is a mono crossover.
        _ if xover.is_some() => match d.repeat.min(filter::CROSSOVER_MAX_CHANNELS) {
            r if r >= 2 => r,
            _ => 0,
        },
        _ => 0,
    };
    let finite = |v: f32| if v.is_finite() { v } else { 0.0 };
    let (ins, outs) = node_pins(&kind, repeat);
    let w = if matches!(kind, Kind::In { .. }) { 108.0 } else { 150.0 };
    let mut node = Node {
        id: d.id,
        kind,
        pos: Pos2::new(finite(d.pos[0]), finite(d.pos[1])),
        params: d.params,
        ins,
        outs,
        w,
        size_override: None,
        xover,
        eq,
        fo,
        mbeq,
        lim,
        controls: d.controls,
        tables: d.tables,
        max_delay: d.max_delay,
        curve: d.curve,
        gcurve: d.general_curve,
        curve_breakpoints: false,
        repeat,
        parent: d.parent,
        case: d.case,
        label: d.label,
        port_slots: None,
        port_labels: Default::default(),
        switch: d.switch.filter(|_| is_group).map(|mut s| {
            s.sanitize();
            s
        }),
        selector: d.selector.filter(|_| mux),
        input_labels: if mux { d.input_labels } else { Vec::new() },
        native: None,
        native_raw: None,
    };
    node.load_native(native);
    // A LevelMeter block's custom size (the only resizable block): other nodes ignore it, and a
    // file value is clamped like the resize grip's so a hand-edited size can't hide the block.
    if node.is_level_meter() {
        node.size_override = size.map(|s| clamp_vu_meter_size(Vec2::new(s[0], s[1])));
    }
    node.sanitize_selector();
    // Older files don't say how the curve was edited: a curve that isn't threshold/ratio-shaped was
    // drawn point by point.
    node.curve_breakpoints = d.curve_breakpoints.unwrap_or_else(|| match (&node.gcurve, &node.kind) {
        (Some(c), Kind::Cell(class)) => {
            general_curve_family(class).is_some_and(|(fam, _)| c.as_compressor(fam).is_none())
        }
        _ => false,
    });
    // The saved params are the compile truth: never rewrite them on load. Control values missing
    // from older files are recovered from the params instead. A grown cell saved with the old
    // per-unit layout (params that don't match SigmaStudio's real coefficients) is re-seeded.
    if let Some(layout) = node.layout() {
        if node.params.len() != layout.names.len() {
            node.seed_defaults();
        } else if node.controls.len() != layout.value_count() {
            node.infer_controls();
        }
    }
    node
}

/// Node ids come from the file. The editor needs them unique (wires, pop-outs, undo and device
/// markers are keyed by id) with headroom for new ids, so if the file's ids can't be used as-is the
/// nodes are renumbered and each wire end is remapped to the first node that carried its id.
pub(crate) fn normalize_ids(doc: &mut project::ProjectFile) {
    let mut seen = std::collections::HashSet::new();
    if doc.nodes.iter().all(|n| n.id < u32::MAX / 2 && seen.insert(n.id)) {
        return;
    }
    let mut first = std::collections::HashMap::new();
    for (i, n) in doc.nodes.iter_mut().enumerate() {
        first.entry(n.id).or_insert(i as u32);
        n.id = i as u32;
    }
    for w in &mut doc.wires {
        for end in [&mut w.from, &mut w.to] {
            end.node = first.get(&end.node).copied().unwrap_or(u32::MAX);
        }
    }
    for n in &mut doc.nodes {
        n.parent = n.parent.and_then(|p| first.get(&p).copied());
    }
}

/// Resolve document wires (node ids) to editor wires (node indices via `index`), dropping any that
/// reference a missing node or an out-of-range pin. Returns the wires and the dropped count.
pub(crate) fn resolve_wires(
    nodes: &[Node],
    index: &std::collections::HashMap<u32, usize>,
    wires: Vec<project::WireDoc>,
) -> (Vec<Wire>, usize) {
    let mut out = Vec::new();
    let mut dropped = 0;
    for w in wires {
        let from =
            index.get(&w.from.node).map(|&i| (i, w.from.pin as usize)).filter(|&(i, p)| p < nodes[i].outs);
        let to = index.get(&w.to.node).map(|&i| (i, w.to.pin as usize)).filter(|&(i, p)| p < nodes[i].ins);
        match (from, to) {
            (Some(from), Some(to)) => {
                out.push(Wire { from, to, elbow: w.elbow, bend: w.bend, route: w.route })
            }
            _ => dropped += 1,
        }
    }
    (out, dropped)
}

/// Path of the self-boot image exported beside a PARAM ESP JSON: same folder, same project stem
/// with `_ESP.bin` (`stereotest_ESP.json` → `stereotest_ESP.bin`; a hand-renamed JSON gets the
/// suffix too: `foo.json` → `foo_ESP.bin`).
pub(crate) fn esp_boot_path(json_path: &std::path::Path) -> std::path::PathBuf {
    let stem = json_path.file_stem().and_then(|s| s.to_str()).unwrap_or("bob_dsp");
    let base = stem.strip_suffix("_ESP").or_else(|| stem.strip_suffix("_esp")).unwrap_or(stem);
    json_path.with_file_name(format!("{base}_ESP.bin"))
}

/// Folder the PARAM ESP pair is exported to: `~/Documents/BOB-ADAU-DSP` (created on demand).
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn esp_export_dir() -> std::path::PathBuf {
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from).unwrap_or_default();
    home.join("Documents").join("BOB-ADAU-DSP")
}

/// Outcome of a successful PARAM ESP export, shown in the confirmation popup
/// ([`App::esp_done_window`]).
#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Debug)]
pub(crate) struct EspExportDone {
    pub json: std::path::PathBuf,
    pub bin: std::path::PathBuf,
    pub controls: usize,
    pub meters: usize,
    pub bin_len: usize,
}

impl App {
    /// Compile the current graph and write program_data.dat, spi_map.dat, a self-boot EEPROM
    /// image and PARAM.h (block parameter addresses) into a folder the user picks (starting in the
    /// project's folder).
    pub(crate) fn export(&mut self) {
        // Always recompile: `last` can predate edits made since the last Compile.
        self.compile();
        if self.last.is_none() {
            return; // compile() already put the error in the status bar
        }
        #[cfg(target_arch = "wasm32")]
        {
            self.set_status("Exporting .dat/EEPROM/PARAM.h is available on the macOS/desktop app.");
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let start = self
                .project_path
                .as_ref()
                .and_then(|p| p.parent().map(|d| d.to_path_buf()))
                .or_else(|| std::env::current_dir().ok());
            self.ask_path(FileFor::Export, move || {
                let mut dlg = rfd::FileDialog::new().set_title("Export compiled program to folder");
                if let Some(dir) = start {
                    dlg = dlg.set_directory(dir);
                }
                dlg.pick_folder()
            });
        }
    }

    /// Write the compiled program's `.dat` files, EEPROM image and `PARAM.h` into `dir`.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn export_to(&mut self, dir: std::path::PathBuf) {
        // The design may have been edited while the dialog was open: export what it is now.
        self.compile();
        let Some(p) = self.last.clone() else {
            return; // compile() already put the error in the status bar
        };
        let mut wrote = Vec::new();
        let mut err = None;
        for (name, bytes) in [
            ("program_data.dat", p.program_data_dat().into_bytes()),
            ("spi_map.dat", p.spi_map_dat().into_bytes()),
            ("adau_boot.bin", p.eeprom_image(&self.hw)),
            ("PARAM.h", self.param_h(&p).into_bytes()),
        ] {
            let path = dir.join(name);
            match project::write_atomic(&path, &bytes) {
                Ok(()) => wrote.push(format!("{} ({}B)", name, bytes.len())),
                Err(e) => {
                    err = Some(format!("{name}: {e}"));
                    break;
                }
            }
        }
        self.set_status(match err {
            Some(e) => format!("Export failed: {e}"),
            None => format!("Exported to {}: {}", dir.display(), wrote.join(", ")),
        });
    }

    /// Export the schematic currently shown as a vector PDF: ask for a file (`<project>.pdf` by
    /// default) and write it once the dialog closes (see [`App::pdf_to_file`]).
    pub(crate) fn export_pdf(&mut self) {
        let ext = format!(".{}", project::EXTENSION);
        let stem = self.doc_name();
        let stem = stem.strip_suffix(&ext).unwrap_or(&stem);
        let name = format!("{stem}.pdf");
        #[cfg(target_arch = "wasm32")]
        {
            let bytes = crate::pdf_export::pdf_bytes(self, self.memory.stats(), self.memory.overflow());
            crate::web_files::download(&name, "application/pdf", &bytes);
            self.set_status(format!("Exported PDF {name} ({} bytes)", bytes.len()));
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let dir = self.project_path.as_ref().and_then(|p| p.parent()).map(|d| d.to_path_buf());
            self.ask_path(FileFor::Pdf, move || {
                let mut dlg = rfd::FileDialog::new()
                    .set_title("Export schematic as PDF")
                    .add_filter("PDF document", &["pdf"])
                    .set_file_name(name);
                if let Some(dir) = dir {
                    dlg = dlg.set_directory(dir);
                }
                dlg.save_file()
            });
        }
    }

    /// Write the current schematic's vector PDF to `path` (forcing a `.pdf` extension).
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn pdf_to_file(&mut self, mut path: std::path::PathBuf) {
        if path.extension().is_none_or(|e| !e.eq_ignore_ascii_case("pdf")) {
            path.set_extension("pdf");
        }
        match crate::pdf_export::export_pdf_to(self, &path) {
            Ok(n) => self.set_status(format!("Exported PDF {} ({n} bytes)", path.display())),
            Err(e) => self.set_status(format!("PDF export failed: {e}")),
        }
    }

    /// Compile the schematic and export the PARAM ESP pair for the ESP32 (`<project>_ESP.json`
    /// plus its paired self-boot image `<project>_ESP.bin`), both named after the `.adauproj`,
    /// into `~/Documents/BOB-ADAU-DSP` (created if missing; an overwrite confirmation is asked
    /// when either file already exists — see [`App::export_param_esp_into`]). An unsaved project
    /// goes through a save dialog starting in that folder.
    pub(crate) fn export_param_esp(&mut self) {
        // Always recompile: `last` can predate edits made since the last Compile.
        self.compile();
        if self.last.is_none() {
            return; // compile() already put the error in the status bar
        }
        let ext = format!(".{}", project::EXTENSION);
        let stem = self.doc_name();
        let stem = stem.strip_suffix(&ext).unwrap_or(&stem).to_string();
        let name = format!("{stem}_ESP.json");
        #[cfg(target_arch = "wasm32")]
        {
            let Some(p) = self.last.clone() else {
                return;
            };
            let (json, controls, meters) = self.esp_config_json(&p);
            let bin = p.eeprom_image(&self.hw);
            let bin_name = format!("{stem}_ESP.bin");
            crate::web_files::download(&name, "application/json", json.as_bytes());
            crate::web_files::download(&bin_name, "application/octet-stream", &bin);
            self.set_status(format!(
                "Exported PARAM ESP: {name} + {bin_name} ({controls} controls, {meters} meters, {}B boot image)",
                bin.len()
            ));
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let dir = esp_export_dir();
            if let Err(e) = std::fs::create_dir_all(&dir) {
                self.set_status(format!("PARAM ESP export failed: cannot create {} ({e})", dir.display()));
                return;
            }
            // Saved project: both files land in the export folder, no dialog.
            if self.project_path.is_some() {
                self.export_param_esp_into(&dir, &name);
                return;
            }
            let name2 = name.clone();
            self.ask_path(FileFor::Esp, move || {
                rfd::FileDialog::new()
                    .set_title("Export PARAM ESP (JSON + self-boot .bin)")
                    .add_filter("JSON", &["json"])
                    .set_file_name(name2)
                    .set_directory(dir)
                    .save_file()
            });
        }
    }

    /// Write the PARAM ESP pair into `dir`, creating the folder if needed. If either exported file
    /// already exists, nothing is written: the JSON path is parked in `self.esp_confirm` so the
    /// overwrite dialog ([`App::esp_confirm_window`]) asks first.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn export_param_esp_into(&mut self, dir: &std::path::Path, name: &str) {
        if let Err(e) = std::fs::create_dir_all(dir) {
            self.set_status(format!("PARAM ESP export failed: cannot create {} ({e})", dir.display()));
            return;
        }
        let path = dir.join(name);
        let bin_path = esp_boot_path(&path);
        if path.exists() || bin_path.exists() {
            self.esp_confirm = Some(path);
            return;
        }
        self.param_esp_to_file(path);
    }

    /// Compile the current schematic and write its ESP32 configuration to `path` (forcing a
    /// `.json` extension) together with the matching self-boot image beside it ([`esp_boot_path`]:
    /// `stereotest_ESP.json` → `stereotest_ESP.bin`). Both come from the same compilation, so the
    /// JSON's `boot_size` / `boot_crc32` fingerprint the exported `.bin`.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn param_esp_to_file(&mut self, mut path: std::path::PathBuf) {
        if path.extension().is_none_or(|e| !e.eq_ignore_ascii_case("json")) {
            path.set_extension("json");
        }
        // The design may have been edited while the dialog was open: export what it is now.
        self.compile();
        let Some(p) = self.last.clone() else {
            return; // compile() already put the error in the status bar
        };
        let (json, controls, meters) = self.esp_config_json(&p);
        let bin = p.eeprom_image(&self.hw);
        let bin_path = esp_boot_path(&path);
        if let Err(e) = project::write_atomic(&path, json.as_bytes()) {
            self.set_status(format!("PARAM ESP export failed: {e}"));
            return;
        }
        match project::write_atomic(&bin_path, &bin) {
            Ok(()) => {
                self.set_status(format!(
                    "Exported PARAM ESP: {} + {} ({controls} controls, {meters} meters, {}B boot image)",
                    path.display(),
                    bin_path.display(),
                    bin.len()
                ));
                self.esp_done =
                    Some(EspExportDone { json: path, bin: bin_path, controls, meters, bin_len: bin.len() });
            }
            Err(e) => {
                self.set_status(format!("PARAM ESP export failed ({e}) — JSON written to {}", path.display()))
            }
        }
    }

    // ---- Project documents (see `project.rs` for the file format) ----

    pub(crate) fn to_doc(&self) -> project::ProjectFile {
        use project::*;
        let nodes = self
            .nodes
            .iter()
            .map(|n| NodeDoc {
                id: n.id,
                kind: match &n.kind {
                    Kind::In { .. } => KindDoc::Input,
                    Kind::Out { digout } => KindDoc::Output { digout: *digout },
                    Kind::Cell(class) => KindDoc::Cell { class: class.clone() },
                    Kind::Group => KindDoc::Group,
                    Kind::PortIn { slot } => KindDoc::PortIn { slot: *slot },
                    Kind::PortOut { slot } => KindDoc::PortOut { slot: *slot },
                },
                pos: [n.pos.x, n.pos.y],
                params: n.params.clone(),
                repeat: n.repeat,
                crossover: n.xover.clone(),
                eq: n.eq.clone(),
                first_order: n.fo.clone(),
                multiband_eq: n.mbeq.clone(),
                limiter: n.lim.clone(),
                controls: n.controls.clone(),
                tables: n.tables.clone(),
                max_delay: n.max_delay,
                curve: n.curve,
                general_curve: n.gcurve.clone(),
                curve_breakpoints: Some(n.curve_breakpoints),
                parent: n.parent,
                case: n.case,
                label: n.label.clone(),
                switch: n.switch.clone(),
                selector: n.selector.clone(),
                input_labels: n.input_labels.clone(),
                native: n
                    .native
                    .clone()
                    .map(NativeDoc::Known)
                    .or_else(|| n.native_raw.clone().map(NativeDoc::Unknown)),
                size: n.size_override.map(|s| [s.x, s.y]),
            })
            .collect();
        let pin = |(ni, p): PinAddr| PinDoc { node: self.nodes[ni].id, pin: p as u16 };
        let wires = self
            .wires
            .iter()
            .map(|w| WireDoc {
                from: pin(w.from),
                to: pin(w.to),
                elbow: w.elbow,
                bend: w.bend,
                route: w.route.clone(),
            })
            .collect();
        let hardware = HardwareDoc {
            emit_registers: self.hw.emit_registers,
            registers: self
                .hw
                .all_regs()
                .iter()
                .map(|r| RegisterDoc { addr: r.addr, value: r.value })
                .collect(),
        };
        let mut doc = ProjectFile::new(nodes, wires, hardware);
        doc.compiler = match self.compiler {
            CompilerMode::Compatible => CompilerDoc::Compatible,
            CompilerMode::Optimised => CompilerDoc::Optimised,
        };
        doc.elide_nops = self.elide_nops;
        doc
    }

    /// Replace the current document with `doc`. Returns how many wires were dropped because they
    /// referenced a missing node or an out-of-range pin. The hardware config becomes `doc`'s; the
    /// user's default (`hardware.txt`) is left alone.
    pub(crate) fn apply_doc(&mut self, doc: project::ProjectFile) -> usize {
        self.reset_document();
        let dropped = self.load_doc_contents(doc);
        self.compile();
        dropped
    }

    /// Replace nodes, wires and hardware with `doc`'s, keeping view and device session state.
    /// Returns how many wires were dropped (missing node / out-of-range pin).
    fn load_doc_contents(&mut self, mut doc: project::ProjectFile) -> usize {
        normalize_ids(&mut doc);
        self.nodes = doc.nodes.into_iter().map(node_from_doc).collect();
        self.wires.clear();
        self.next_id = self.nodes.iter().map(|n| n.id + 1).max().unwrap_or(0);
        sanitize_hierarchy(&mut self.nodes);
        self.refresh_groups();
        self.fix_scope();
        let index: std::collections::HashMap<u32, usize> =
            self.nodes.iter().enumerate().map(|(i, n)| (n.id, i)).collect();
        crate::native::fit_placeholder_pins(&mut self.nodes, &index, &doc.wires);
        let (wires, dropped) = resolve_wires(&self.nodes, &index, doc.wires);
        self.wires = wires;
        let mut hw = HardwareConfig::default();
        hw.emit_registers = doc.hardware.emit_registers;
        for r in doc.hardware.registers {
            hw.set_reg(r.addr, r.value);
        }
        self.hw = hw;
        self.compiler = match doc.compiler {
            project::CompilerDoc::Compatible => CompilerMode::Compatible,
            project::CompilerDoc::Optimised => CompilerMode::Optimised,
        };
        self.elide_nops = doc.elide_nops;
        dropped
    }

    /// Restore an undo/redo snapshot in place: pan/zoom, device/live state and pop-outs of nodes
    /// that still exist are kept; the selection keeps the nodes that survive.
    pub(crate) fn restore_snapshot(&mut self, bytes: &[u8]) {
        let Ok(doc) = project::ProjectFile::from_bytes(bytes) else {
            return;
        };
        let sel_ids: Vec<u32> =
            self.sel_nodes.iter().filter_map(|&i| self.nodes.get(i).map(|n| n.id)).collect();
        // The restored hardware config is the document's; the user's default is left alone.
        self.load_doc_contents(doc);
        self.sel_nodes =
            self.nodes.iter().enumerate().filter(|(_, n)| sel_ids.contains(&n.id)).map(|(i, _)| i).collect();
        self.sel_wires.clear();
        self.marquee = None;
        self.drag_wire = None;
        self.route_drag = None;
        let ids: Vec<u32> = self.nodes.iter().map(|n| n.id).collect();
        self.popups.retain(|id| ids.contains(id));
        self.compile();
    }

    /// Empty the canvas and drop all per-document session state. Node ids restart from 0, so
    /// anything keyed by id (device-loaded markers, pop-outs) must be cleared, and Live/Meters turned
    /// off since they were gated on the previous graph.
    pub(crate) fn reset_document(&mut self) {
        self.nodes.clear();
        self.wires.clear();
        self.next_id = 0;
        self.scope.clear();
        self.sel_nodes.clear();
        self.sel_wires.clear();
        self.marquee = None;
        self.drag_wire = None;
        self.route_drag = None;
        self.popups.clear();
        self.last = None;
        self.on_device.clear();
        self.live = false;
        self.live_pending = None;
        self.live_dirty_since = None;
        self.meters = false;
        self.meter_layout_sig = 0;
        self.vu_peak.clear();
        self.memory = MemoryWatch::default();
        self.needs_fit = true;
    }

    /// Signature of the live document. Encodes the whole document: for the rare moments that must
    /// be exact (save / load / close / discard prompts), not for every frame.
    pub(crate) fn doc_sig(&self) -> u64 {
        crate::history::doc_sig(&self.to_doc().to_bytes())
    }

    /// Exact "unsaved changes" check, including an edit still in progress (a drag, a focused text
    /// field). Encodes the document; the close / New / Open prompts use it.
    pub(crate) fn is_dirty(&self) -> bool {
        self.doc_sig() != self.saved_sig
    }

    /// Cheap "unsaved changes" check for every frame (the title marker): compares the undo
    /// history's settled document, whose signature is only recomputed when a step is recorded,
    /// undone or redone, or the history is reset (load / New / import). Every document edit ends
    /// up as a history step, so this agrees with [`App::is_dirty`] once the edit settles, and
    /// undoing back to the saved state reads as clean.
    pub(crate) fn title_dirty(&self) -> bool {
        self.history.current_sig() != self.saved_sig
    }

    pub(crate) fn doc_name(&self) -> String {
        self.project_path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Untitled".into())
    }

    /// Run `action`, first asking to save if it would discard unsaved changes.
    pub(crate) fn request(&mut self, action: DocAction) {
        if self.is_dirty() {
            self.confirm = Some(action);
        } else {
            self.perform(action);
        }
    }

    pub(crate) fn perform(&mut self, action: DocAction) {
        match action {
            DocAction::New => {
                self.reset_document();
                self.hw = crate::hardware_panel::load_default_hardware();
                self.refresh_hw_notes();
                self.project_path = None;
                self.saved_sig = self.doc_sig();
                self.reset_history();
                self.set_status("New project.");
            }
            DocAction::Example(k) => self.open_example(k),
            #[cfg(target_arch = "wasm32")]
            DocAction::Open(_) => {
                if let Some(p) = self.web_pending.take() {
                    self.open_web_file(&p.name, &p.bytes);
                } else {
                    crate::web_files::pick_file(".adauproj,.dspproj");
                }
            }
            #[cfg(not(target_arch = "wasm32"))]
            DocAction::Open(Some(path)) => self.open_path(path),
            #[cfg(not(target_arch = "wasm32"))]
            DocAction::Open(None) => self.ask_path(FileFor::Open, || {
                rfd::FileDialog::new()
                    .add_filter("adau-editor project", &[project::EXTENSION])
                    .add_filter("SigmaStudio project", &["dspproj"])
                    .pick_file()
            }),
            DocAction::Quit => {
                self.allow_close = true;
                self.quit_requested = true;
            }
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn open_path(&mut self, path: std::path::PathBuf) {
        // Absolute, so later saves go to the same file even if the working directory differs from
        // where a relative command-line path was given.
        let path = std::fs::canonicalize(&path).unwrap_or(path);
        if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("dspproj")) {
            self.import_dspproj(path);
            return;
        }
        match project::ProjectFile::load(&path) {
            Ok(doc) => {
                let dropped = self.apply_doc(doc);
                self.project_path = Some(path.clone());
                self.saved_sig = self.doc_sig();
                self.reset_history();
                let recent = self.push_recent(path.clone());
                let mut msg = format!("Opened {}.", path.display());
                if dropped > 0 {
                    msg += &format!(" Warning: dropped {dropped} wire(s) pointing at missing nodes/pins.");
                }
                msg += &recent.err().unwrap_or_default();
                self.set_status(msg);
            }
            Err(e) => {
                if matches!(e, project::LoadError::Io(_)) {
                    self.recent.retain(|p| p != &path);
                    let recent = self.save_recent().err().unwrap_or_default();
                    self.set_status(format!("Couldn't open {}: {e}.{recent}", path.display()));
                    return;
                }
                self.set_status(format!("Couldn't open {}: {e}", path.display()));
            }
        }
    }

    /// Open a file chosen in the browser's file picker: a project (`.adauproj`) or an import
    /// (`.dspproj`). The browser has no filesystem paths, so the name is the document's name.
    #[cfg(target_arch = "wasm32")]
    pub(crate) fn open_web_file(&mut self, name: &str, bytes: &[u8]) {
        if name.to_ascii_lowercase().ends_with(".dspproj") {
            self.import_dspproj_bytes(name, bytes);
            return;
        }
        match project::ProjectFile::from_bytes(bytes) {
            Ok(doc) => {
                let dropped = self.apply_doc(doc);
                self.project_path = Some(std::path::PathBuf::from(name));
                self.saved_sig = self.doc_sig();
                self.reset_history();
                let mut msg = format!("Opened {name}.");
                if dropped > 0 {
                    msg += &format!(" Warning: dropped {dropped} wire(s) pointing at missing nodes/pins.");
                }
                self.set_status(msg);
            }
            Err(e) => self.set_status(format!("Couldn't open {name}: {e}")),
        }
    }

    /// Save to the current file, or ask for one if untitled; then run `then` (an action that asked
    /// to save first) if the document was saved.
    pub(crate) fn save_then(&mut self, then: Option<DocAction>) {
        match self.project_path.clone() {
            Some(path) => {
                if self.write_to(path) {
                    if let Some(action) = then {
                        self.perform(action);
                    }
                }
            }
            None => self.save_as_then(then),
        }
    }

    pub(crate) fn save(&mut self) {
        self.save_then(None);
    }

    pub(crate) fn save_as(&mut self) {
        self.save_as_then(None);
    }

    /// Ask for a file and save to it; then run `then` if the document was saved.
    fn save_as_then(&mut self, then: Option<DocAction>) {
        let name = format!(
            "{}.{}",
            self.doc_name().trim_end_matches(&format!(".{}", project::EXTENSION)),
            project::EXTENSION
        );
        #[cfg(target_arch = "wasm32")]
        {
            if self.write_to(std::path::PathBuf::from(name)) {
                if let Some(action) = then {
                    self.perform(action);
                }
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let dir = self.project_path.as_ref().and_then(|p| p.parent()).map(|d| d.to_path_buf());
            self.ask_path(FileFor::SaveAs { then }, move || {
                let mut dlg = rfd::FileDialog::new()
                    .add_filter("adau-editor project", &[project::EXTENSION])
                    .set_file_name(name);
                if let Some(dir) = dir {
                    dlg = dlg.set_directory(dir);
                }
                dlg.save_file()
            });
        }
    }

    /// Show a file dialog (built and run by `dialog`) without blocking the window; the answer is
    /// handled by [`App::poll_file_dialog`] according to `purpose`. One at a time.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn ask_path(
        &mut self,
        purpose: FileFor,
        dialog: impl FnOnce() -> Option<std::path::PathBuf> + Send + 'static,
    ) {
        if self.file_dialog.is_some() {
            self.set_status("A file dialog is already open.");
            return;
        }
        let ctx = self.egui_ctx.clone();
        self.file_dialog =
            Some(crate::file_dialog::Pending::spawn(purpose, ctx, egui::ViewportId::ROOT, dialog));
    }

    /// Carry out the answer of the main window's file dialog, once it is closed. Runs every frame
    /// (also while the main window is hidden: Render is started from the Simulation window).
    pub(crate) fn poll_file_dialog(&mut self) {
        let Some((purpose, path)) = crate::file_dialog::take_answer(&mut self.file_dialog) else {
            return;
        };
        match (purpose, path) {
            // Open was asked after the unsaved-changes prompt; Import asks now that it has a file.
            #[cfg(not(target_arch = "wasm32"))]
            (FileFor::Open, Some(path)) => self.open_path(path),
            #[cfg(not(target_arch = "wasm32"))]
            (FileFor::Import, Some(path)) => self.request(DocAction::Open(Some(path))),
            (FileFor::Open, None) => self.set_status("Open cancelled (no file chosen)."),
            (FileFor::Import, None) => self.set_status("Import cancelled (no file chosen)."),
            (FileFor::SaveAs { then }, Some(mut path)) => {
                if path.extension().is_none_or(|e| e != project::EXTENSION) {
                    path.set_extension(project::EXTENSION);
                }
                if self.write_to(path) {
                    if let Some(action) = then {
                        self.perform(action);
                    }
                }
            }
            (FileFor::SaveAs { .. }, None) => {
                self.set_status("Save cancelled (no file chosen) — the project is not saved.")
            }
            #[cfg(not(target_arch = "wasm32"))]
            (FileFor::Export, Some(dir)) => self.export_to(dir),
            (FileFor::Export, None) => self.set_status("Export cancelled (no folder chosen)."),
            #[cfg(not(target_arch = "wasm32"))]
            (FileFor::Render, Some(path)) => self.render_to_file(path),
            (FileFor::Render, None) => self.set_status("Render cancelled (no file chosen)."),
            #[cfg(not(target_arch = "wasm32"))]
            (FileFor::Pdf, Some(path)) => self.pdf_to_file(path),
            (FileFor::Pdf, None) => self.set_status("PDF export cancelled (no file chosen)."),
            #[cfg(not(target_arch = "wasm32"))]
            (FileFor::Esp, Some(path)) => self.param_esp_to_file(path),
            (FileFor::Esp, None) => self.set_status("PARAM ESP export cancelled (no file chosen)."),
            #[cfg(target_arch = "wasm32")]
            _ => {}
        }
    }

    /// Confirm the naming popup: save the untitled project as `<dir>/<name>.adauproj`.
    /// A file that already exists is not overwritten unless `overwrite` is set (`Exists` is
    /// returned so the popup can ask first). In the browser the named project is downloaded.
    pub(crate) fn name_project_into(
        &mut self,
        dir: &std::path::Path,
        name: &str,
        overwrite: bool,
    ) -> NameOutcome {
        let Some(name) = clean_project_name(name) else {
            return NameOutcome::Invalid;
        };
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (dir, overwrite);
            let file = format!("{name}.{}", project::EXTENSION);
            return if self.write_to(std::path::PathBuf::from(file)) {
                NameOutcome::Saved
            } else {
                NameOutcome::Invalid
            };
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let path = dir.join(format!("{name}.{}", project::EXTENSION));
            if path.exists() && !overwrite {
                return NameOutcome::Exists;
            }
            if let Err(e) = std::fs::create_dir_all(dir) {
                self.set_status(format!("Project naming failed: cannot create {} ({e})", dir.display()));
                return NameOutcome::Invalid;
            }
            if self.write_to(path) {
                NameOutcome::Saved
            } else {
                NameOutcome::Invalid
            }
        }
    }

    /// In-app popup opened by double-clicking `Untitled` in the top bar: names the project and
    /// saves it as `<name>.adauproj` in `~/Documents/BOB-ADAU-DSP`, asking before overwriting an
    /// existing file.
    pub(crate) fn name_project_window(&mut self, ctx: &egui::Context) {
        let Some(prompt) = self.name_prompt.as_mut() else {
            return;
        };
        #[cfg(not(target_arch = "wasm32"))]
        let dir = esp_export_dir();
        #[cfg(target_arch = "wasm32")]
        let dir = std::path::PathBuf::new();
        let mut confirm = false;
        let mut cancel = false;
        egui::Window::new("Nommer le projet")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.label("Nom du fichier projet (.adauproj) :");
                let edit = ui.add(
                    egui::TextEdit::singleline(&mut prompt.name)
                        .hint_text("ex. stereotest")
                        .desired_width(260.0),
                );
                if prompt.focus {
                    edit.request_focus();
                    prompt.focus = false;
                }
                // A different name needs its own overwrite check.
                if edit.changed() {
                    prompt.overwrite = false;
                }
                let clean = clean_project_name(&prompt.name);
                #[cfg(not(target_arch = "wasm32"))]
                let folder = dir.display().to_string();
                #[cfg(target_arch = "wasm32")]
                let folder = "téléchargement navigateur".to_string();
                if prompt.overwrite {
                    let warn = egui::Color32::from_rgb(255, 179, 0);
                    let name = clean.clone().unwrap_or_default();
                    ui.colored_label(
                        warn,
                        format!("{name}.{} existe déjà dans {folder} — l'écraser ?", project::EXTENSION),
                    );
                } else {
                    ui.label(format!("Dossier : {folder}"));
                }
                if clean.is_none() && !prompt.name.trim().is_empty() {
                    ui.colored_label(
                        egui::Color32::from_rgb(255, 120, 110),
                        "Nom invalide (pas de / \\ : ni . ou ..)",
                    );
                }
                let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    let label = if prompt.overwrite { "Écraser" } else { "Enregistrer" };
                    let save_clicked = ui.add_enabled(clean.is_some(), egui::Button::new(label)).clicked();
                    if clean.is_some() && (save_clicked || enter) {
                        confirm = true;
                    }
                    if ui.button("Annuler").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                        cancel = true;
                    }
                });
            });
        if cancel {
            self.name_prompt = None;
        } else if confirm {
            let (name, overwrite) =
                self.name_prompt.as_ref().map(|p| (p.name.clone(), p.overwrite)).unwrap_or_default();
            match self.name_project_into(&dir, &name, overwrite) {
                NameOutcome::Saved => self.name_prompt = None,
                NameOutcome::Exists => {
                    if let Some(p) = self.name_prompt.as_mut() {
                        p.overwrite = true;
                    }
                }
                NameOutcome::Invalid => {}
            }
        }
    }

    pub(crate) fn write_to(&mut self, path: std::path::PathBuf) -> bool {
        #[cfg(target_arch = "wasm32")]
        {
            let stem = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| format!("Untitled.{}", project::EXTENSION));
            let ext = format!(".{}", project::EXTENSION);
            let name = if stem.to_ascii_lowercase().ends_with(&ext) { stem } else { format!("{stem}{ext}") };
            let bytes = self.to_doc().to_bytes();
            crate::web_files::download(&name, "application/octet-stream", &bytes);
            self.project_path = Some(std::path::PathBuf::from(&name));
            self.saved_sig = self.doc_sig();
            self.set_status(format!("Saved {name} (downloaded — the browser keeps its own copy)."));
            true
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let doc = self.to_doc();
            match doc.save(&path) {
                Ok(()) => {
                    self.project_path = Some(path.clone());
                    self.saved_sig = self.doc_sig();
                    let recent = self.push_recent(path.clone()).err().unwrap_or_default();
                    self.set_status(format!("Saved {}.{recent}", path.display()));
                    true
                }
                Err(e) => {
                    self.set_status(format!("Save failed: {e}"));
                    false
                }
            }
        }
    }

    /// Put `path` first in the recent-files list and save it (see [`App::save_recent`] for the
    /// error).
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn push_recent(&mut self, path: std::path::PathBuf) -> Result<(), String> {
        let path = std::fs::canonicalize(&path).unwrap_or(path);
        self.recent.retain(|p| p != &path);
        self.recent.insert(0, path);
        self.recent.truncate(MAX_RECENT);
        self.save_recent()
    }

    /// File-menu keyboard shortcuts (Ctrl/Cmd + N, O, S, Shift+S).
    pub(crate) fn file_shortcuts(&mut self, ctx: &egui::Context) {
        // The shift variant must be consumed first: Ctrl+S also matches Ctrl+Shift+S logically.
        if ctx.input_mut(|i| i.consume_shortcut(&SC_SAVE_AS)) {
            self.save_as();
        }
        if ctx.input_mut(|i| i.consume_shortcut(&SC_SAVE)) {
            self.save();
        }
        if ctx.input_mut(|i| i.consume_shortcut(&SC_OPEN)) {
            self.request(DocAction::Open(None));
        }
        if ctx.input_mut(|i| i.consume_shortcut(&SC_NEW)) {
            self.request(DocAction::New);
        }
    }

    pub(crate) fn file_menu(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let item = |ui: &mut egui::Ui, label: &str, sc: Option<&egui::KeyboardShortcut>| {
            let mut b = egui::Button::new(label);
            if let Some(sc) = sc {
                b = b.shortcut_text(ctx.format_shortcut(sc));
            }
            ui.add(b).clicked()
        };
        if item(ui, "New", Some(&SC_NEW)) {
            ui.close();
            self.request(DocAction::New);
        }
        if item(ui, "Open…", Some(&SC_OPEN)) {
            ui.close();
            self.request(DocAction::Open(None));
        }
        // The submenu must be created directly in the menu's Ui: egui closes it when the pointer moves
        // to another item of *that* Ui, so wrapping it (e.g. in add_enabled_ui) keeps it stuck open.
        if self.recent.is_empty() {
            ui.add_enabled(false, egui::Button::new("Open Recent"));
        } else {
            ui.menu_button("Open Recent", |ui| {
                for p in self.recent.clone() {
                    let label = p
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_else(|| p.display().to_string());
                    if ui.button(label).on_hover_text(p.display().to_string()).clicked() {
                        ui.close();
                        self.request(DocAction::Open(Some(p)));
                    }
                }
            });
        }
        ui.menu_button("Examples", |ui| {
            for (k, ex) in crate::demos::EXAMPLES.iter().enumerate() {
                let hover = match ex.file {
                    Some(f) => format!("{}\n\nAlso in the source tree as examples/{}.", ex.about, f.name),
                    None => ex.about.to_string(),
                };
                if ui.button(ex.title).on_hover_text(hover).clicked() {
                    ui.close();
                    self.request(DocAction::Example(k));
                }
            }
        });
        if item(ui, "Import SigmaStudio Project…", None) {
            ui.close();
            #[cfg(target_arch = "wasm32")]
            crate::web_files::pick_file(".dspproj");
            #[cfg(not(target_arch = "wasm32"))]
            self.ask_path(FileFor::Import, || {
                rfd::FileDialog::new().add_filter("SigmaStudio project", &["dspproj"]).pick_file()
            });
        }
        ui.separator();
        if item(ui, "Save", Some(&SC_SAVE)) {
            ui.close();
            self.save();
        }
        if item(ui, "Save As…", Some(&SC_SAVE_AS)) {
            ui.close();
            self.save_as();
        }
        ui.separator();
        if item(ui, "Export .dat + EEPROM + PARAM.h…", None) {
            ui.close();
            self.export();
        }
        if item(ui, "Export PDF…", None) {
            ui.close();
            self.export_pdf();
        }
        if item(ui, "Export PARAM ESP…", None) {
            ui.close();
            self.export_param_esp();
        }
        ui.separator();
        if item(ui, "Quit", None) {
            ui.close();
            self.request(DocAction::Quit);
        }
    }

    /// The "save changes?" dialog shown while a document-replacing action is pending.
    pub(crate) fn confirm_window(&mut self, ctx: &egui::Context) {
        let Some(action) = self.confirm.clone() else {
            return;
        };
        let verb = match action {
            DocAction::Quit => "quitting",
            DocAction::New => "starting a new project",
            DocAction::Open(_) => "opening another project",
            DocAction::Example(_) => "opening an example",
        };
        egui::Window::new("Unsaved changes")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.label(format!("Save changes to {} before {verb}?", self.doc_name()));
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.button("Save").clicked() {
                        self.confirm = None;
                        self.save_then(Some(action.clone()));
                    }
                    if ui.button("Don't save").clicked() {
                        self.confirm = None;
                        self.perform(action.clone());
                    }
                    if ui.button("Cancel").clicked() {
                        self.confirm = None;
                        #[cfg(target_arch = "wasm32")]
                        {
                            self.web_pending = None;
                        }
                    }
                });
            });
    }

    /// Overwrite confirmation shown before a PARAM ESP export replaces an existing file pair.
    pub(crate) fn esp_confirm_window(&mut self, ctx: &egui::Context) {
        let Some(path) = self.esp_confirm.clone() else {
            return;
        };
        let bin_path = esp_boot_path(&path);
        let mut overwrite = false;
        let mut cancel = false;
        egui::Window::new("Overwrite PARAM ESP export")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                for p in [&path, &bin_path] {
                    if p.exists() {
                        ui.label(format!("{} already exists.", p.display()));
                    }
                }
                ui.label("Overwrite existing file(s)?");
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.button("Overwrite").clicked() {
                        overwrite = true;
                    }
                    if ui.button("Cancel").clicked() {
                        cancel = true;
                    }
                });
            });
        if overwrite {
            self.esp_confirm = None;
            #[cfg(not(target_arch = "wasm32"))]
            self.param_esp_to_file(path);
        } else if cancel {
            self.esp_confirm = None;
            self.set_status("PARAM ESP export cancelled (existing files kept).");
        }
    }

    /// Confirmation popup shown once the PARAM ESP pair has been written: the two created files,
    /// their folder, and that the pair can now be opened with BOB-PROG-DSP.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn esp_done_window(&mut self, ctx: &egui::Context) {
        let Some(done) = self.esp_done.clone() else {
            return;
        };
        let dir = done.json.parent().map(|d| d.display().to_string()).unwrap_or_default();
        let name =
            |p: &std::path::Path| p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let json_name = name(&done.json);
        let bin_name = name(&done.bin);
        let mut close = false;
        egui::Window::new("PARAM ESP — export terminé")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.label(egui::RichText::new("Les deux fichiers ont bien été créés :").strong());
                ui.label(format!("• {json_name} ({} contrôles, {} VU-mètres)", done.controls, done.meters));
                ui.label(format!("• {bin_name} ({} octets, image Self-Boot)", done.bin_len));
                ui.add_space(6.0);
                ui.label(format!("Dossier : {dir}"));
                ui.add_space(6.0);
                ui.label("Vous pouvez maintenant l'ouvrir avec BOB-PROG-DSP");
                ui.label(
                    "(page « Fichiers & Flash EEPROM » : le .json en configuration, le .bin en image Self-Boot).",
                );
                ui.add_space(8.0);
                if ui.button("OK").clicked() {
                    close = true;
                }
            });
        if close {
            self.esp_done = None;
        }
    }

    /// Keep the window title (and, in the browser, the tab title) in sync with the document name,
    /// the unsaved marker and the app version.
    pub(crate) fn update_title(&mut self, ctx: &egui::Context) {
        let title = format!(
            "{}{} — {APP_NAME} v{APP_VERSION}",
            if self.title_dirty() { "• " } else { "" },
            self.doc_name()
        );
        if title != self.title_shown {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            #[cfg(target_arch = "wasm32")]
            if let Some(doc) = web_sys::window().and_then(|w| w.document()) {
                doc.set_title(&title);
            }
            self.title_shown = title;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn document_round_trips_through_project_file() {
        // apply_doc persists the hardware config; keep that out of the real user config dir.
        let cfg = std::env::temp_dir().join(format!("adau-editor-test-{}", std::process::id()));
        std::env::set_var("XDG_CONFIG_HOME", &cfg);

        let mut app = App::new();
        app.add_node_at(Kind::Cell("CrossoverFilter3WayAlgSP".into()), Pos2::new(10.0, 20.0));
        app.set_crossover_channels(0, 3);
        app.add_node_at(Kind::Cell(MULTIBAND_EQ_CLASS.into()), Pos2::new(30.0, 40.0));
        app.add_node_at(Kind::Cell("AdderAlg".into()), Pos2::new(50.0, 60.0));
        let adder = app.nodes.len() - 1;
        app.apply_repeat(adder, 4);
        app.wires.push(Wire {
            from: (1, 0),
            to: (adder, 3),
            elbow: false,
            bend: Some(0.25),
            route: Vec::new(),
        });
        app.hw.emit_registers = !app.hw.emit_registers;

        let bytes = app.to_doc().to_bytes();
        let mut loaded = App::new();
        let dropped = loaded.apply_doc(project::ProjectFile::from_bytes(&bytes).unwrap());

        assert_eq!(dropped, 0);
        assert_eq!(loaded.to_doc().to_bytes(), bytes);
        assert_eq!(loaded.nodes[adder].ins, app.nodes[adder].ins);
        // The crossover's channel count (and so its pins) survives.
        let xo = &loaded.nodes[0];
        assert_eq!((xo.repeat, xo.ins, xo.outs), (3, 3, 9));
        assert_eq!(loaded.next_id, app.next_id);
        assert_eq!(loaded.hw.emit_registers, app.hw.emit_registers);
        let _ = std::fs::remove_dir_all(cfg);
    }

    /// Cost of the unsaved-changes check on a large document (~300 nodes): run with
    /// `cargo test -p adau-editor --release dirty_check_cost -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn dirty_check_cost() {
        let cfg = std::env::temp_dir().join(format!("adau-editor-test3-{}", std::process::id()));
        std::env::set_var("XDG_CONFIG_HOME", &cfg);
        let mut app = App::new();
        let kinds = [
            "Gain1940AlgNS",
            MULTIBAND_EQ_CLASS,
            "CrossoverFilter2WayAlgDP",
            "EQ1940Single",
            "AdderAlg",
            "SingleBandLevelDetS",
        ];
        for i in 0..300 {
            let pos = Pos2::new((i % 20) as f32 * 150.0, (i / 20) as f32 * 120.0);
            app.add_node_at(Kind::Cell(kinds[i % kinds.len()].into()), pos);
            if i > 0 && app.nodes[i - 1].outs > 0 && app.nodes[i].ins > 0 {
                app.wires.push(Wire {
                    from: (i - 1, 0),
                    to: (i, 0),
                    elbow: false,
                    bend: None,
                    route: Vec::new(),
                });
            }
        }
        app.saved_sig = app.doc_sig();
        app.reset_history();
        let bytes = app.to_doc().to_bytes().len();
        let n = 200;
        let t = web_time::Instant::now();
        for _ in 0..n {
            std::hint::black_box(app.is_dirty());
        }
        let full = t.elapsed() / n;
        let t = web_time::Instant::now();
        for _ in 0..n {
            std::hint::black_box(app.title_dirty());
        }
        let cached = t.elapsed() / n;
        let t = web_time::Instant::now();
        for _ in 0..n {
            std::hint::black_box(app.to_doc().to_bytes());
        }
        let serialize = t.elapsed() / n;
        println!(
            "{} nodes, {} wires, {bytes} B document: full check {full:?}, serialize alone {serialize:?}, \
             cached check {cached:?}",
            app.nodes.len(),
            app.wires.len()
        );
        let _ = std::fs::remove_dir_all(cfg);
    }

    #[test]
    fn wires_to_missing_pins_are_dropped_on_load() {
        let cfg = std::env::temp_dir().join(format!("adau-editor-test2-{}", std::process::id()));
        std::env::set_var("XDG_CONFIG_HOME", &cfg);

        let app = App::new_demo(); // In -> EQ -> Out, ids 0..2
        let mut doc = app.to_doc();
        doc.wires.push(project::WireDoc {
            from: project::PinDoc { node: 0, pin: 0 },
            to: project::PinDoc { node: 99, pin: 0 },
            elbow: false,
            bend: None,
            route: Vec::new(),
        });
        doc.wires.push(project::WireDoc {
            from: project::PinDoc { node: 1, pin: 7 },
            to: project::PinDoc { node: 2, pin: 0 },
            elbow: false,
            bend: None,
            route: Vec::new(),
        });
        let mut loaded = App::new();
        assert_eq!(loaded.apply_doc(doc), 2);
        assert_eq!(loaded.wires.len(), app.wires.len());
        let _ = std::fs::remove_dir_all(cfg);
    }

    /// A LevelMeter block's size: wider default, saved in the document when resized, restored on
    /// load (clamped to the grip's bounds), and absent for blocks left at their default.
    #[test]
    fn level_meter_size_is_saved_restored_and_clamped() {
        let cfg = std::env::temp_dir().join(format!("adau-editor-test-vu-size-{}", std::process::id()));
        std::env::set_var("XDG_CONFIG_HOME", &cfg);
        let mut app = App::new();
        app.add_node_at(Kind::Cell(sigma100::native::level_meter::CLASS.into()), Pos2::new(0.0, 0.0));
        let n = app.nodes.len() - 1;
        assert_eq!(
            app.nodes[n].size(),
            VU_METER_DEFAULT,
            "a fresh LevelMeter block starts at the wider default"
        );
        assert_eq!(app.to_doc().nodes[n].size, None, "a default-sized block writes no size key");

        app.nodes[n].size_override = Some(Vec2::new(300.0, 160.0));
        let doc = app.to_doc();
        assert_eq!(doc.nodes[n].size, Some([300.0, 160.0]));
        let bytes = doc.to_bytes();
        let mut loaded = App::new();
        loaded.apply_doc(project::ProjectFile::from_bytes(&bytes).unwrap());
        assert_eq!(loaded.nodes[n].size_override, Some(Vec2::new(300.0, 160.0)));
        assert_eq!(loaded.nodes[n].size(), Vec2::new(300.0, 160.0));

        // A hand-edited / absurd size is clamped to the resize grip's own bounds.
        let mut huge = app.to_doc();
        huge.nodes[n].size = Some([9_999.0, 1.0]);
        let mut clamped = App::new();
        clamped.apply_doc(huge);
        assert_eq!(clamped.nodes[n].size(), Vec2::new(VU_METER_MAX.x, VU_METER_MIN.y));
        let _ = std::fs::remove_dir_all(cfg);
    }

    /// Double-click on `Untitled`: the typed name cleans up, saves `<name>.adauproj` into the
    /// chosen folder and an existing file is not overwritten until confirmed.
    #[test]
    fn naming_a_project_cleans_the_name_and_confirms_overwrite() {
        let cfg = std::env::temp_dir().join(format!("adau-editor-name-cfg-{}", std::process::id()));
        std::env::set_var("XDG_CONFIG_HOME", &cfg);
        let dir = std::env::temp_dir().join(format!("adau-editor-name-dir-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);

        assert_eq!(clean_project_name("  stereotest  "), Some("stereotest".into()));
        assert_eq!(clean_project_name("stereotest.adauproj"), Some("stereotest".into()));
        assert_eq!(clean_project_name("STEREOTEST.ADauProj"), Some("STEREOTEST".into()));
        assert_eq!(clean_project_name("   "), None);
        assert_eq!(clean_project_name("a/b"), None);
        assert_eq!(clean_project_name("a:b"), None);
        assert_eq!(clean_project_name(".."), None);

        let mut app = App::new();
        app.open_example(2);
        assert!(app.project_path.is_none(), "an example starts untitled");
        assert_eq!(app.doc_name(), "Untitled");

        // Naming the untitled project creates the folder if needed and gives it its file name.
        assert_eq!(app.name_project_into(&dir, "stereotest", false), NameOutcome::Saved);
        let path = dir.join("stereotest.adauproj");
        assert_eq!(app.project_path.as_deref(), Some(path.as_path()));
        assert_eq!(app.doc_name(), "stereotest.adauproj");

        // Existing file: asks first, leaves it untouched, then writes once overwrite is confirmed.
        let saved = std::fs::read(&path).unwrap();
        std::fs::write(&path, b"keep me").unwrap();
        let mut other = App::new();
        other.open_example(2);
        assert_eq!(other.name_project_into(&dir, "stereotest", false), NameOutcome::Exists);
        assert_eq!(std::fs::read(&path).unwrap(), b"keep me");
        assert!(other.project_path.is_none());
        assert_eq!(other.name_project_into(&dir, "stereotest", true), NameOutcome::Saved);
        assert_eq!(std::fs::read(&path).unwrap(), saved);
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(cfg);
    }
}
