# Changelog

All notable changes to this project are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow
[Semantic Versioning](https://semver.org/).

The release workflow uses the section whose heading matches the tag (`## [0.1.0]` for `v0.1.0`) as
the GitHub release notes.

## [Unreleased]

## [0.1.1] - 2026-12-29

### Added

- **Nommage rapide d'un nouveau projet**: le nom du document est affiché dans la barre supérieure
  de l'éditeur (`Untitled` tant que le projet n'est pas enregistré, avec l'astérisque des
  modifications non enregistrées) ; **double-cliquer sur `Untitled`** ouvre un popup « Nommer le
  projet » (champ nom + Enregistrer / Annuler, touche Entrée) qui enregistre
  `<nom>.adauproj` dans `~/Documents/BOB-ADAU-DSP` (dossier créé au besoin) ; si le fichier
  existe déjà, le popup demande de confirmer l'écrasement. Un projet enregistré affiche son nom
  de fichier (chemin complet en info-bulle).
- **Export `PARAM ESP` en un clic (JSON + image Self-Boot)**: le bouton `PARAM ESP` (et
  File ▸ Export PARAM ESP…) écrit désormais en une fois le JSON `<projet>_ESP.json` et l'image
  Self-Boot `<projet>_ESP.bin` (même compilation : `boot_size` / `boot_crc32` identiques),
  nommés d'après le fichier `.adauproj` (ex. `stereotest.adauproj` → `stereotest_ESP.json` +
  `stereotest_ESP.bin`) et déposés dans `~/Documents/BOB-ADAU-DSP` (dossier créé s'il manque) ;
  si l'un des deux fichiers existe déjà, une confirmation d'écrasement est demandée ; une fois
  les deux fichiers écrits, un popup confirme leur création, rappelle le dossier
  `~/Documents/BOB-ADAU-DSP` et indique qu'ils peuvent être ouverts avec BOB-PROG-DSP ; un
  dialogue de sauvegarde ne s'ouvre que pour un projet non enregistré — le couple est prêt à être
  importé dans le firmware
  BOB-PROG-DSP (web : deux téléchargements, le navigateur peut demander d'autoriser les
  téléchargements multiples). Le JSON est écrit en premier ; un échec du `.bin` est signalé sans
  supprimer le JSON
- **Export `PARAM ESP` ▸ métadonnées de l'image Self-Boot**: `bob_dsp_config.json` gagne le mode
  compilateur (`compiler_mode`), la taille exacte de l'image (`boot_size`), son CRC-32 IEEE 802.3
  (`boot_crc32`, `boot_crc32_hex`), et la position du bloc Parameter RAM dans l'image
  (`boot_param_ram_offset`, `boot_param_ram_words`, déduite des messages du fichier) — de quoi
  laisser un patcheur EEPROM (ESP32) vérifier que le JSON et `adau_boot.bin` viennent de la même
  compilation et retoucher les mots de Parameter RAM en place. Ajout rétrocompatible
  (`schema_version` reste `1`)
- **Export `PARAM.h`**: File ▸ Export now also writes a C header of the compiled design's block
  parameter addresses, like SigmaStudio's `*_PARAM.h`: one `MOD_<BLOCK>` section per block with
  `_COUNT`, and per coefficient `_ADDR` (parameter-RAM word address, decimal) and `_FIXPT` (default
  5.23 word, hex); plus the control-port map (I2C `0x34`, parameter/program/register bases) and a
  `param_5_23()` helper, for an external controller (an ESP32 tuning the DSP over I2C). The
  addresses follow the design and the compiler mode (Optimised / Compatible)
- **Hardware configuration ▸ Wondom APM2 pots**: one button sets the project's registers to the
  APM2 board's pot wiring (the same preset new projects start from), keeping the emit-registers
  switch
- **Window size remembered**: resizing the main window is saved to `ui.txt` (`window.size=WxH`, in
  whole logical points, once the size settles or on exit) and the window reopens at that size;
  sizes below 480 × 320 are raised to that minimum and the window is kept within the display
- **Export PDF**: la page est encadrée et porte en haut la ligne « BOB ADAU DSP : crée par DERO
  DIDIER , licence MIT » ; en bas, un cartouche en français donne le nom du fichier, le nombre de
  blocs et de branchements, les trois mémoires ADAU1701 restantes (programme, paramètres, données),
  la date et l'heure de création
- **Export `PARAM ESP` ▸ sélecteurs de mux**: les multiplexeurs index en mode Panel exposent dans
  `ui_params` l'index `select` (`value`, `min`, `max`) et ses `options` (libellés des entrées
  renommées dans l'éditeur, dans l'ordre des index) pour le widget `select` de BOB-PROG-DSP ;
  `docs/PARAM-ESP-FORMAT.md` documente le champ `options`

### Changed

- **Default hardware configuration**: new projects, the examples and startup now begin from the
  Wondom APM2 board's pot setup (`HardwareConfig::apm2()`): MP2/MP3/MP8/MP9 as Aux ADC
  (`0x0820 = 0x44FF44`, `0x0821 = 0x00FF00`), DACs powered (`0x0822 = 0x0000`), control ADC
  enabled (`0x0824 = 0x8000`). *Reset to baseline* still gives SigmaStudio's values. A
  `hardware.txt` saved by an older version is ignored (`hardware.txt` gains a `version=2` line) so
  the new default applies without any action
- **Device ▸ Connection**: default self-boot EEPROM setup is now 8 KB, 16-byte pages, 2-byte
  address; 16-byte pages are safe for every 24Cxx from 2 KB up (64-byte pages corrupted 24C64 parts
  with 32-byte pages)
- **Native.AuxAdc follows its pin**: the native Aux ADC block now claims its channel's MP pin like
  the SigmaStudio Aux ADC input — the channel picker names the pin and its role, picking a channel
  sets the pin to Aux ADC and enables the control ADC, and the block is flagged (and noted after a
  compile) when the hardware configuration sets that pin otherwise

### Fixed

- **Write EEPROM**: the self-boot image now writes all 1024 program words (NOPs after the used
  ones) like the live download. The DSP's program RAM is not cleared by a power cycle and the core
  runs all 1024 words every sample, so the stale words a trimmed image left after the program ran
  too: on an APM2 board the volume potentiometer then controlled only the left channel after a
  self-boot while both worked in the live download. The image is about 5 KB even for a small design
  (8 KB EEPROM is the default; a 2 KB one is too small)

## [0.1.0] - 2026-12-14

First public release.

### Added

- **Schematic editor** (egui): SigmaStudio's cell library (original names, toolbox tree, pin
  labels) curated to ADAU1701 cells, variant-heavy cells as one entry with selectors, undo/redo,
  clipboard, favorites, search, multi-corner wire routes
- **Native blocks**: gain (volume, mute, polarity), parametric EQ, first-order filters, crossover
  (2 to 6 ways, optionally phase-aligned), mixer / router with matrix editor (replaces mixers,
  crossfades, muxes, demuxes), delay (0 samples a true pass-through),
  compressor / limiter / gate with curve editor, signal generators, control and I/O blocks
- Native blocks: any channel count, simulator-checked against the SigmaStudio cells they replace,
  compiled to those cells when keeping SigmaStudio's parameter addresses
- **Settings panels for every cell**: SigmaStudio's controls, units, ranges and formulas; raw
  coefficients under "Advanced"
- **Filter design** with live plots (magnitude, optional phase, crossover sum): crossovers
  (Linkwitz-Riley, Butterworth, Bessel; single or double precision; 1 to 8 channels per design)
  and parametric EQ bit-identical to SigmaStudio, first-order filters, standard and free-form
  compressor/limiter curves
- **Growable cells** (adders, mixers, splitters, multi-channel gain/mute, delays) at every unit
  count SigmaStudio supports
- **Sub-diagrams and Switch / Case**: selected from the panel, a pin, GPIO pins or a pot; ports
  added, removed, named and reordered from Properties
- **Compiler**: 1024-word program, parameter RAM, `spi_map`; byte-exact with SigmaStudio on all
  246 single-cell oracles and the reference projects; `.dat` exports; checked against
  SigmaStudio's pipeline rules
- **Small programs by default**: native blocks, shared crossfades, dead-code removal, optional NOP
  removal; sound-identical in the simulator to SigmaStudio's program
- **Keep SigmaStudio's parameter addresses** (Tools ▸ Compiler): exactly SigmaStudio's program, for
  boards tuned by a microcontroller; on for imported `.dspproj` projects
- **Hardware** over an ADI USBi or clone, or SigmaStudio's TCP/IP protocol: live download, live
  tuning (safeload), EEPROM writing, register setup
- **Device ▸ Connection**: EEPROM size, page size and address width
- **Per-project hardware configuration**: File ▸ New and examples start from your default
  (**Set as default** / **Reset to default** in the Hardware panel)
- **USBi on Windows**: SigmaStudio's driver used directly (SigmaStudio keeps working); otherwise
  **Device ▸ USBi Driver** binds WinUSB and back (driver switch tested on real Windows)
- **I2C status**: a board that doesn't answer reported at once ("no I2C device answered at
  0x34"), not as a timeout
- **Help ▸ About**: build, OS, USBi backend and Windows driver, with **Copy** for bug reports
- **Simulation mode**: test signals or audio files, scope, spectrum, WAV render, PipeWire / JACK
  ports on Linux
- **Recovery tools**: *Analyze* (a board's program back to a cell graph, native blocks included),
  *Monitor* (a schematic from a board's own parameter writes)
- **`.dspproj` import** (ADAU1701): T-junctions, hierarchical boards, cell settings,
  crossovers/EQ, hardware registers
- **Self-boot EEPROM image** in SigmaStudio's layout (trimmed program, page-aligned interface
  registers, end message), byte-identical to SigmaStudio's for a reference project
- **EEPROM writes**: capacity check, full read-back verify, progress, cancel; armed Write button
  disarms after a timeout; closing mid-transfer asks first
- TCP transfers resynchronise after an error
- **File ▸ Examples**: 2-way active crossover, 3-way active speaker (native blocks only), 2.1 with
  subwoofer pot, tone control + volume pot, test signal generator, GPIO switch and source select
- Named cells and outputs; delays in ms, metres or samples
- **`.adauproj` project files** (format v1, frozen, later changes additive), recent files
- Linux desktop integration; udev rule (`packaging/linux/70-adau-usbi.rules`) for the USBi
  without root
- **Release builds**: Linux (x86-64), Windows (x86-64), macOS (Apple Silicon, unsigned, untested)
- CI: rustfmt, clippy, rustdoc, tests, licence check; same lint gate locally via `.githooks/`
- `THIRD-PARTY-LICENSES.md` (cargo-about) in the release archives
- [Hardware test plan](docs/HARDWARE-TEST-PLAN.md) for everything not yet confirmed on a board

### Experimental

Tested against mocks and the simulator, not yet confirmed on real hardware:

- Live tuning through safeload
- Program read-back
- Writing the EEPROM with our image
- TCP bridge
- USB transfers on Windows (the driver switch is tested on real Windows, the CyUSB path is not)

### Hardened

- `.dspproj` import: count and size validation, BinaryFormatter walk bounded by input size, fuzzed
- Data RAM and parameter RAM overflow reported, not wrapped
- Compressor curve generation terminates on non-finite breakpoints
- Atomic project and export writes (no truncated project after a crash)
- Unsaved-changes marker no longer re-encodes the document every frame
- Windows: no console window; start-up retries without multisampling when no matching OpenGL
  configuration exists

[Unreleased]: https://github.com/Bar2019/BOB-ADAU-DSP/compare/v0.1.1...HEAD
[0.1.1]: https://github.com/Bar2019/BOB-ADAU-DSP/releases/tag/v0.1.1
[0.1.0]: https://github.com/Bar2019/BOB-ADAU-DSP/releases/tag/v0.1.0
