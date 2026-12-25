//! The self-boot EEPROM image follows SigmaStudio's layout: the 2.1 reference factory project compiles to
//! the board's own `e2prom.bin` byte for byte.

use sigma100::compile::{compile_ic, CompiledProgram};
use sigma100::download::{self, msg};
use sigma100::dspproj::import;
use sigma100::filter::CrossoverDesign;
use sigma100::hardware::HardwareConfig;
use sigma100::schematic::{Boundary, Ic, PinRef};

#[path = "common/re_testdata.rs"]
mod re_testdata;

fn eeprom() -> Vec<u8> {
    re_testdata::read("e2prom.bin")
}

fn reference_2_1() -> CompiledProgram {
    let p = import(&re_testdata::read("dspproj/factory_board.dspproj")).unwrap();
    compile_ic(&p.ic()).unwrap()
}

/// SigmaStudio's own image: the program trimmed to its used words, as the reference board's
/// `e2prom.bin` holds it. [`CompiledProgram::eeprom_image`] writes NOPs to all 1024 words instead.
fn sigmastudio_image(c: &CompiledProgram, hw: &HardwareConfig) -> Vec<u8> {
    let params = c.param_ram_words(c.coeff_used.max(1) as usize);
    let program = c.program_words_5b();
    download::eeprom_image(hw, &params, &program[..c.program_len()])
}

/// One 40-bit program word as stored in the image: all zeros in the data/coeff/address bits, NOP in
/// the mux field.
const NOP_WORD: [u8; 5] = [0, 0, 0, 0, 1];

/// A self-contained design in the 2.1 reference project's spirit: a DC source and a 2-way DP crossover to two DACs.
fn sample() -> CompiledProgram {
    let mut ic = Ic::new();
    let input = ic.add_boundary("ICSigma100In", Boundary::In { in_channels: 2 });
    let dc = ic.add("DCInpAlg", vec![0.25]);
    let xo = ic.add_crossover("CrossoverFilter2WayAlgDP", CrossoverDesign::two_way_lr4(150.0, 48000.0));
    let (low, high, dac) = (
        ic.add_boundary("ICSigma100Out", Boundary::Out { digout: 8 }),
        ic.add_boundary("ICSigma100Out", Boundary::Out { digout: 9 }),
        ic.add_boundary("ICSigma100Out", Boundary::Out { digout: 10 }),
    );
    ic.connect(PinRef { cell: input, pin: 1 }, PinRef { cell: xo, pin: 1 });
    ic.connect(PinRef { cell: xo, pin: 2 }, PinRef { cell: low, pin: 1 });
    ic.connect(PinRef { cell: xo, pin: 3 }, PinRef { cell: high, pin: 1 });
    ic.connect(PinRef { cell: dc, pin: 1 }, PinRef { cell: dac, pin: 1 });
    compile_ic(&ic).unwrap()
}

/// The trimmed layout equals SigmaStudio's image, and what follows it in the 2 KB dump is unused
/// (zero). Our image is the same with the program padded to all 1024 words.
#[re_oracle::test]
fn reference_2_1_eeprom_image_is_byte_exact() {
    let real = eeprom();
    let c = reference_2_1();
    assert_eq!(c.program_len(), 266, "SigmaStudio writes 266 program words");
    let hw = HardwareConfig::default();
    let theirs = sigmastudio_image(&c, &hw);
    assert_eq!(theirs.len(), 0x7B3, "image length");
    if let Some(i) = download::first_mismatch(&theirs, &real[..theirs.len()]) {
        panic!("first difference at offset {i:#06x}: ours {:#04x}, SigmaStudio {:#04x}", theirs[i], real[i]);
    }
    assert!(real[theirs.len()..].iter().all(|&b| b == 0), "unused tail");
    // The registers flag doesn't change the self-boot image (it always configures + starts).
    assert_eq!(sigmastudio_image(&c, &hw.clone().with_emit_registers(false)), theirs);
    // Every block is SigmaStudio's except the program, written out to all 1024 words.
    let ours = download::decode_blocks(&c.eeprom_image(&hw)).unwrap();
    let sig = download::decode_blocks(&theirs).unwrap();
    for (a, b) in ours.iter().zip(&sig) {
        if a.address == download::addr::PROGRAM_RAM {
            assert_eq!(a.data.len(), 1024 * 5, "full program");
            assert_eq!(&a.data[..266 * 5], &b.data[..], "used program words");
            assert!(a.data[266 * 5..].chunks(5).all(|w| w == NOP_WORD), "NOP padding");
        } else {
            assert_eq!(a, b);
        }
    }
    assert_eq!(ours.len(), sig.len());
}

/// The image's messages, in order: stop, NOPs, interface registers, params, program, registers,
/// run, end-and-wait-for-write-back.
#[test]
fn eeprom_image_layout() {
    let c = sample();
    let img = c.eeprom_image(&HardwareConfig::default());
    assert_eq!(&img[..8], &[1, 0, 5, 0, 0x08, 0x1C, 0x00, 0x58], "core stop 0x0058");
    assert!(img[8..0x1A].iter().all(|&b| b == msg::NOP), "18 no-ops");
    assert_eq!(*img.last().unwrap(), msg::END_WAIT_WRITEBACK);
    let blocks = download::decode_blocks(&img).unwrap();
    let addrs: Vec<u32> = blocks.iter().map(|b| b.address).collect();
    let mut want = vec![0x081C, 0x0800, 0x0000, 0x0400];
    want.extend(0x081C..=0x0827);
    want.push(0x081C);
    assert_eq!(addrs, want);
    assert_eq!(blocks[1].data, vec![0; 32], "interface registers cleared");
    assert_eq!(blocks[2].data.len(), c.coeff_used as usize * 4, "coeff_used param words");
    let used = c.program_len();
    assert!(used < 1024);
    assert_eq!(blocks[3].data.len(), 1024 * 5, "full program (NOPs after the used words)");
    assert_eq!(blocks[3].data[..used * 5], c.program_words_5b()[..used].concat()[..], "used program words");
    assert!(blocks[3].data[used * 5..].chunks(5).all(|w| w == NOP_WORD), "NOP padding");
    assert_eq!(blocks.last().unwrap().data, vec![0x00, 0x1C], "core run last");
}

/// The same layout on the 2.1 reference factory project, with SigmaStudio's own sizes, and decoding the
/// board's real 2 KB dump gives the same blocks.
#[re_oracle::test]
fn eeprom_image_layout_reference_2_1() {
    let c = reference_2_1();
    let hw = HardwareConfig::default();
    let img = sigmastudio_image(&c, &hw);
    assert_eq!(&img[..8], &[1, 0, 5, 0, 0x08, 0x1C, 0x00, 0x58], "core stop 0x0058");
    assert!(img[8..0x1A].iter().all(|&b| b == msg::NOP), "18 no-ops");
    assert_eq!(0x20 % download::WRITEBACK_PAGE, 0, "interface data starts on a page");
    assert_eq!(*img.last().unwrap(), msg::END_WAIT_WRITEBACK);
    let blocks = download::decode_blocks(&img).unwrap();
    let addrs: Vec<u32> = blocks.iter().map(|b| b.address).collect();
    let mut want = vec![0x081C, 0x0800, 0x0000, 0x0400];
    want.extend(0x081C..=0x0827);
    want.push(0x081C);
    assert_eq!(addrs, want);
    assert_eq!(blocks[1].data, vec![0; 32], "interface registers cleared");
    assert_eq!(blocks[2].data.len(), 115 * 4, "coeff_used param words");
    assert_eq!(blocks[3].data.len(), 266 * 5, "trimmed program");
    assert_eq!(blocks.last().unwrap().data, vec![0x00, 0x1C], "core run last");
    // Decoding the real 2 KB dump (trailing zeros after the end message) gives the same blocks.
    assert_eq!(download::decode_blocks(&eeprom()).unwrap(), blocks);
    // Our image keeps every block and writes the program out to all 1024 words.
    let ours = download::decode_blocks(&c.eeprom_image(&hw)).unwrap();
    assert_eq!(ours[3].data.len(), 1024 * 5);
    assert_eq!(&ours[3].data[..266 * 5], &blocks[3].data[..]);
    assert!(ours[3].data[266 * 5..].chunks(5).all(|w| w == NOP_WORD), "NOP padding");
    assert_eq!(ours[..3], blocks[..3]);
    assert_eq!(ours[4..], blocks[4..]);
}

/// Non-default registers: a changed core value carries into the stop write, interface registers
/// are written once at the head (not again at the tail), a changed GPIO register before the block.
#[test]
fn eeprom_image_with_changed_registers() {
    let c = sample();
    let mut hw = HardwareConfig::default();
    hw.set_reg(0x081C, 0x001D); // 96 kHz
    hw.set_reg(0x0801, 0x0102_0304);
    hw.set_reg(0x0808, 0x0004);
    let blocks = download::decode_blocks(&c.eeprom_image(&hw)).unwrap();
    assert_eq!(blocks[0].data, vec![0x00, 0x59]);
    assert_eq!(&blocks[1].data[4..8], &[1, 2, 3, 4]);
    assert_eq!(blocks.iter().filter(|b| b.address == 0x0801 || b.address == 0x0800).count(), 1);
    let gpio = blocks.iter().position(|b| b.address == 0x0808).unwrap();
    assert_eq!(blocks[gpio + 1].address, 0x081C, "GPIO register right before the config block");
    assert_eq!(blocks[gpio + 1].data, vec![0x00, 0x1D]);
}

/// Both images write all 1024 program words: the live download because the DSP may still hold a
/// longer previous program, the self-boot because the program RAM is not cleared at power-on and
/// the core runs all 1024 words every sample.
#[test]
fn both_images_write_the_full_program() {
    let c = sample();
    let hw = HardwareConfig::default();
    let live = download::decode_blocks(&c.boot_image_with(c.coeff_used as usize, &hw)).unwrap();
    let live_prog = live.iter().find(|b| b.address == download::addr::PROGRAM_RAM).unwrap();
    assert_eq!(live_prog.data.len(), 1024 * 5);
    let eeprom = download::decode_blocks(&c.eeprom_image(&hw)).unwrap();
    let eeprom_prog = eeprom.iter().find(|b| b.address == download::addr::PROGRAM_RAM).unwrap();
    assert_eq!(eeprom_prog.data.len(), 1024 * 5);
    assert_eq!(eeprom_prog.data, live_prog.data);
    let used = c.program_len();
    assert!(used < 1024);
    assert!(eeprom_prog.data[used * 5..].chunks(5).all(|w| w == NOP_WORD), "NOP padding");
}

#[test]
fn capacity_check() {
    assert!(download::check_eeprom_capacity(2048, 2048).is_ok());
    let e = download::check_eeprom_capacity(2049, 2048).unwrap_err();
    assert!(e.contains("2049") && e.contains("2048") && e.contains("16 kbit"), "{e}");
}

#[test]
fn first_mismatch_names_the_offset() {
    assert_eq!(download::first_mismatch(&[1, 2, 3], &[1, 2, 3]), None);
    assert_eq!(download::first_mismatch(&[1, 2, 3], &[1, 9, 3]), Some(1));
    assert_eq!(download::first_mismatch(&[1, 2, 3], &[1, 2]), Some(2));
}
