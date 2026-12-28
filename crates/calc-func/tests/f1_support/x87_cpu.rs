//! CPU provenance and exact expectations for measured vendor-dependent x87 rows.
//! Excel itself on Intel has not been measured for these inputs. These expectations describe
//! calc-func's hardware instructions, and on a build where a software model answers the four
//! (Hybrid, Soft) the model's vendor where the model reproduces it (dc-gj1cr.11). Excel build
//! 20527 on the AMD machine independently
//! agrees with all 15 AMD results (2026-10-31, CalcFunc-Evidence b047ad6a).
//! That observation does not measure Excel on Intel or replace other Excel answers.

#![allow(dead_code)] // Shared by unit and integration suites with different callers.

pub struct CaptureCpu {
    pub vendor: &'static str,
    pub model: &'static str,
}

pub const AMD_RYZEN_7_4800H: CaptureCpu = CaptureCpu {
    vendor: "AuthenticAMD",
    model: "AMD Ryzen 7 4800H",
};

impl CaptureCpu {
    /// Whether this build compares with an Excel capture made on this CPU: only when it answers
    /// as the capture's vendor ([`answering_vendor`]: the processor on Hard, the vendor model on
    /// Hybrid and Soft).
    pub fn compares_on_active_backend(&self) -> bool {
        let vendor = answering_vendor();
        if vendor.as_slice() != self.vendor.as_bytes() {
            eprintln!(
                "Skipping x87 comparison with {} ({}): this build answers as {}",
                self.model,
                self.vendor,
                String::from_utf8_lossy(&vendor)
            );
            return false;
        }
        true
    }
}

/// Whether the build runs the processor's own x87 (`Hard`, the default on x86_64); otherwise a
/// vendor model answers the four (mirrors `excel_numeric::Chosen`).
fn hardware() -> bool {
    cfg!(all(
        target_arch = "x86_64",
        not(feature = "soft-x87"),
        not(feature = "x87-amd"),
        not(feature = "x87-intel")
    )) && keeps_64_bits()
}

/// Mirrors `excel_numeric::keeps_64_bits`: Windows on an ARM processor runs a program for Intel with x87 registers of 53
/// bits, and calc-func then answers in software.
#[cfg(all(windows, target_arch = "x86_64"))]
fn keeps_64_bits() -> bool {
    let (small, mut left) = (f64::from_bits(0x3c30_0000_0000_0000), 0.0_f64);
    let (mut before, word) = (0_u16, 0x037f_u16);
    // SAFETY: works out 1 + 2^-60 - 1 with 64 bits asked for, leaves the x87 stack empty and puts the control word back.
    unsafe {
        core::arch::asm!(
            "fnstcw word ptr [{before}]",
            "fldcw word ptr [{word}]",
            "fld1",
            "fadd qword ptr [{small}]",
            "fld1",
            "fsubp st(1), st",
            "fstp qword ptr [{left}]",
            "fnclex",
            "fldcw word ptr [{before}]",
            before = in(reg) &raw mut before,
            word = in(reg) &raw const word,
            small = in(reg) &raw const small,
            left = in(reg) &raw mut left,
            out("st(0)") _, out("st(1)") _, out("st(2)") _, out("st(3)") _,
            out("st(4)") _, out("st(5)") _, out("st(6)") _, out("st(7)") _,
            options(nostack)
        );
    }
    left == small
}

#[cfg(not(all(windows, target_arch = "x86_64")))]
const fn keeps_64_bits() -> bool {
    true
}

#[cfg(target_arch = "x86_64")]
fn cpuid_vendor() -> [u8; 12] {
    // Leaf 0 reports the CPU vendor in EBX, EDX, ECX.
    let id = core::arch::x86_64::__cpuid(0);
    let mut vendor = [0; 12];
    vendor[..4].copy_from_slice(&id.ebx.to_le_bytes());
    vendor[4..8].copy_from_slice(&id.edx.to_le_bytes());
    vendor[8..].copy_from_slice(&id.ecx.to_le_bytes());
    vendor
}

/// The CPUID vendor this build answers as for the four instructions the manuals leave open
/// (F2XM1, FYL2X, FPATAN, FPTAN): the processor's own on Hard, `GenuineIntel` with `x87-intel`
/// alone (Hybrid-Intel, Soft-Intel), `AuthenticAMD` otherwise (Hybrid-AMD, Soft-AMD: the wasm32
/// and `soft-x87` default). docs/design/x87-in-calc-func.md, "Backends".
pub fn answering_vendor() -> [u8; 12] {
    #[cfg(target_arch = "x86_64")]
    if hardware() {
        return cpuid_vendor();
    }
    if cfg!(all(feature = "x87-intel", not(feature = "x87-amd"))) {
        *b"GenuineIntel"
    } else {
        *b"AuthenticAMD"
    }
}

/// Whether this build answers the four as Intel: an Intel processor on Hard, or the Intel model.
pub fn answers_as_intel() -> bool {
    answering_vendor() == *b"GenuineIntel"
}

/// Whether a vendor's software model (soft87.rs, `intel` and `amd`) gives that vendor's measured
/// result on the rows listed here through `instruction`. Other rows expect
/// `software_bits` on a model build. When a model learns a
/// listed row, its entry changes here with it (the test
/// `x87_cpu_expects_what_the_chosen_backend_answers` fails until it does).
fn model_reproduces(vendor: &str, instruction: &str) -> bool {
    // Both FYL2X models match their vendor on all 13 listed LN rows (dc-gj1cr.5).
    // Intel FPTAN also gives the recorded Intel COS store (dc-gj1cr.7).
    matches!(
        (vendor, instruction),
        ("GenuineIntel" | "AuthenticAMD", "FYL2X") | ("GenuineIntel", "FPTAN")
    )
}

pub struct Measurement {
    pub vendor: &'static str,
    pub bits: u64,
    pub measured_on: &'static str,
}

pub struct Row {
    pub function: &'static str,
    pub input: u64,
    pub software_bits: u64,
    pub hardware: [Measurement; 2],
}

const AMD_LN: &str = "AMD Ryzen 7 4800H, Windows; existing x87_excel_ground_truth.tsv pin";
const AMD_COS: &str =
    "AMD Ryzen 7 4800H, Windows; existing COS.json cos-tan-held-0043 pin (Excel build 20228)";
const INTEL: &str = "dna-koderbot, Linux x86_64, Intel Haswell under KVM, 2026-10-30; codex-runs/dnacalc-setup/native-tests.log and codex-runs/phase3-land/elementary-hard.jsonl";

// (function, input, AMD result, Intel result, software result, AMD measurement source).
// The original assertion stopped on the first difference. Measuring all 249 EXP/LN rows found
// 13 vendor-dependent LN inputs; COS has one among 31,200 pinned witness rows.
// EXP's former Intel offset disappeared with the reciprocal change in 5f7ce1957.
pub const ROWS: &[Row] = &[
    Row::new(
        "LN",
        0x11f544676cf1bf2f,
        0xc07fddf2ad7e124d,
        0xc07fddf2ad7e124c,
        0xc07fddf2ad7e124c,
        AMD_LN,
    ),
    Row::new(
        "LN",
        0x1eb393c13e56f40a,
        0xc07708d724444078,
        0xc07708d724444077,
        0xc07708d724444077,
        AMD_LN,
    ),
    Row::new(
        "LN",
        0x2d20badbb5556728,
        0xc06a12f75473f581,
        0xc06a12f75473f580,
        0xc06a12f75473f580,
        AMD_LN,
    ),
    Row::new(
        "LN",
        0x2d3693905c941f14,
        0xc069f331dcfe7f08,
        0xc069f331dcfe7f07,
        0xc069f331dcfe7f07,
        AMD_LN,
    ),
    Row::new(
        "LN",
        0x2e68258fb8991289,
        0xc0684b9c09fc3ba6,
        0xc0684b9c09fc3ba5,
        0xc0684b9c09fc3ba5,
        AMD_LN,
    ),
    Row::new(
        "LN",
        0x420be30a078fed72,
        0x40376deebfb7f46e,
        0x40376deebfb7f46d,
        0x40376deebfb7f46d,
        AMD_LN,
    ),
    Row::new(
        "LN",
        0x4574658f6970c8b6,
        0x404e9eafb5cc42c6,
        0x404e9eafb5cc42c5,
        0x404e9eafb5cc42c5,
        AMD_LN,
    ),
    Row::new(
        "LN",
        0x461d6906690fdadb,
        0x40512261215c415e,
        0x40512261215c415d,
        0x40512261215c415d,
        AMD_LN,
    ),
    Row::new(
        "LN",
        0x4d7d2f67e7585ef8,
        0x4062ca44831b0c3a,
        0x4062ca44831b0c39,
        0x4062ca44831b0c39,
        AMD_LN,
    ),
    Row::new(
        "LN",
        0x4fb4742155e8cc52,
        0x4065dd65ac726cee,
        0x4065dd65ac726ced,
        0x4065dd65ac726ced,
        AMD_LN,
    ),
    Row::new(
        "LN",
        0x501baf60a3904e63,
        0x40666c2b3ad75615,
        0x40666c2b3ad75614,
        0x40666c2b3ad75614,
        AMD_LN,
    ),
    Row::new(
        "LN",
        0x559d2eada7837182,
        0x406e0dc1bc5d2a56,
        0x406e0dc1bc5d2a55,
        0x406e0dc1bc5d2a55,
        AMD_LN,
    ),
    Row::new(
        "LN",
        0x6fffb3b90594a629,
        0x4080a82aa75e37f7,
        0x4080a82aa75e37f6,
        0x4080a82aa75e37f6,
        AMD_LN,
    ),
    Row::new(
        "COS",
        0x4062a6de023b2c9c,
        0xbf86a175abef3a94,
        0xbf86a175abef3a93,
        0xbf86a175abef3a94,
        AMD_COS,
    ),
];

pub fn find(function: &str, input: u64) -> Option<&'static Row> {
    ROWS.iter()
        .find(|row| row.function == function && row.input == input)
}

impl Row {
    const fn new(
        function: &'static str,
        input: u64,
        amd: u64,
        intel: u64,
        software_bits: u64,
        amd_source: &'static str,
    ) -> Self {
        Self {
            function,
            input,
            software_bits,
            hardware: [
                Measurement {
                    vendor: AMD_RYZEN_7_4800H.vendor,
                    bits: amd,
                    measured_on: amd_source,
                },
                Measurement {
                    vendor: "GenuineIntel",
                    bits: intel,
                    measured_on: INTEL,
                },
            ],
        }
    }

    pub fn for_vendor(&self, vendor: &str) -> &Measurement {
        self.hardware
            .iter()
            .find(|m| m.vendor == vendor)
            .unwrap_or_else(|| {
                panic!(
                    "{}({:#018x}): no measured hardware-x87 result for CPUID vendor {vendor:?}",
                    self.function, self.input
                )
            })
    }

    #[cfg(target_arch = "x86_64")]
    pub fn hardware_bits(&self) -> u64 {
        let vendor = cpuid_vendor();
        self.for_vendor(core::str::from_utf8(&vendor).expect("CPUID vendor is not ASCII"))
            .bits
    }

    /// The instruction of the four through which the row's function differs between vendors.
    pub fn instruction(&self) -> &'static str {
        match self.function {
            "LN" => "FYL2X",
            "COS" => "FPTAN",
            other => panic!("x87_cpu row of {other}: name its instruction"),
        }
    }

    /// What this build gives on the row: the answering vendor's measured result on Hard and where
    /// that vendor's model reproduces it, otherwise the exact rounding (`software_bits`).
    pub fn expected_bits(&self) -> u64 {
        let vendor = answering_vendor();
        let vendor = core::str::from_utf8(&vendor).expect("CPUID vendor is not ASCII");
        if hardware() || model_reproduces(vendor, self.instruction()) {
            self.for_vendor(vendor).bits
        } else {
            self.software_bits
        }
    }
}
