//! Excel-faithful elementary numeric core (W108).
//!
//! # Backend dispatch
//! The public entry points ([`excel_exp`], [`excel_log`], [`excel_log10`], the powers, the
//! trigonometric chains and the x87 double-rounded operations) are **bit-exact to 64-bit
//! Microsoft Excel** on `x86_64`, where they run x87 instructions (control word `0x133F`,
//! precision 64, as measured). The exponential and logarithm chains are in [`x87_chains`]
//! behind a documented interface (under licence review, dc-96l). Each sequence is written once
//! over the [`Fpu`] trait; on other targets
//! (wasm32) it runs on [`soft87`], the x87 in software (dc-8dg). The software x87 is exact for
//! the arithmetic, the loads and stores and the remainder. For the four transcendental
//! instructions the chains reach (`F2XM1`, `FYL2X`, `FPATAN`, `FPTAN`) the manuals do not fix the
//! last bit and Intel and AMD differ, so the software x87 answers them through a vendor model
//! ([`SoftAmd`], [`SoftIntel`]; dc-gj1cr.9): where a model is not yet measured it rounds the
//! exact value once, which can differ from the hardware by one unit of the 64-bit significand,
//! and a binary64 result then differs only where that unit decides the binary64 rounding. The
//! tests measure the rates. See `docs/design/x87-in-calc-func.md`, "Backends".
//!
//! # Portable core (`expm1`/`log1p`/`sqrt` substrate)
//! [`exp_portable`] / [`log_portable`] are a pure-Rust, zero-dependency port of
//! Arm optimized-routines' `exp` and `log` (Szabolcs Nagy; `math/exp.c`, `math/log.c`,
//! `math/exp_data.c`, `math/log_data.c` of <https://github.com/ARM-software/optimized-routines>
//! at 2ee4b0d4, MIT OR Apache-2.0 WITH LLVM-exception, used under MIT; Copyright (c) 2018-2025
//! Arm Limited; notice in `deploy/notices/ported.txt`), configured without fused multiply-add
//! and without the rounding intrinsics, `EXP_TABLE_BITS=7` / `LOG_TABLE_BITS=7`, `EXP_POLY_ORDER=5`,
//! `LOG_POLY_ORDER=6`, `LOG_POLY1_ORDER=12`. Changed from the C: written in Rust, the errno and
//! exception-flag tails dropped (they do not change the returned value). `excel_expm1` /
//! `excel_log1p` are our own, built on those same argument-reduction + polynomial kernels;
//! `excel_sqrt` is the hardware SQRTSD
//! (SSE2), IEEE-754 correctly-rounded by definition. These have no Excel
//! worksheet counterpart (they are internal composition helpers) and so are not
//! routed through the x87 backend.
//!
//! # Provenance
//! `tables.rs` (`EXP_INVLN2N`, `EXP_TAB`, `LOG_TAB`, …) holds Arm's `__exp_data` (N = 128) and
//! `__log_data` (N = 128, with `tab2`) as bit patterns; every value equals Arm's
//! `math/exp_data.c` and `math/log_data.c` at 2ee4b0d4 (checked value for value, dc-96l).
//!
//! # Determinism contract
//! * **NO `f64::mul_add` / FMA anywhere.** Every `a*b + c` is two separate IEEE
//!   ops, so the result never depends on whether the target has hardware FMA.
//!   (Rust's default codegen never contracts `a*b + c` into an FMA — that only
//!   happens under explicit `mul_add` or fast-math, neither of which we use.)
//! * No calls into the platform libm. `f64::sqrt` maps to hardware SQRTSD
//!   (SSE2), IEEE-754 correctly-rounded on every target, hence deterministic.
//! * `double_t == f64` here (matching MSVC x64 `FLT_EVAL_METHOD == 0`, the
//!   environment in which the reference was validated).
//!
//! # Accuracy
//! `<= ~0.502 ULP` vs the correctly-rounded result everywhere ("faithful"
//! rounding), i.e. correctly rounded on ~99.5% of inputs. This matches Excel's
//! own ~0.502-ULP bespoke routine on ~99% of inputs; the residual near-midpoint
//! rows (where a faithful core rounds the opposite way) are the tracked W108
//! discrepancy, not a defect.
//!
//! # External validation
//! The W108 prototype compared the core bit for bit with the reference C built without fused
//! multiply-add, and expm1/log1p with an mpmath (240-bit) correctly rounded corpus. The in-crate
//! golden-witness test below pins a handful of those correctly rounded witnesses so any
//! accidental change to the core is caught without the large corpus files.

#![allow(clippy::excessive_precision)]
// Staged for the financial/math kernels (W108 next step). Until those call
// sites land, the `pub(crate)` entry points and their backing tables have no
// in-crate caller, so silence dead_code here rather than crate-wide.
#![allow(dead_code)]

mod tables;
use tables::*;
use crate::value::{NumericMode, ProcessorModel};

/// The x87 hardware backend — the only site emitting x87 assembly, used on
/// `x86_64` to reproduce Excel bit-for-bit. See the module docs for provenance.
#[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
mod x87;

/// The x87 in software (dc-8dg): the extended format and the x87 operations the chains below
/// run, in portable Rust, for the targets without the hardware.
mod soft87;

/// Excel's exponential and logarithm chains on the x87, behind the interface its module docs
/// describe: written clean-room under dc-96l.3 from Intel's documented instruction set.
mod x87_chains;
pub(crate) use x87_chains::{
    excel_beta_basym, excel_beta_bgrat, excel_beta_bgrat_prefactor, excel_beta_bup160_rescaled,
    excel_beta_fraction, excel_beta_power_series, excel_beta_up_sum, excel_deviance_series,
    excel_exp, excel_exp_compensated, excel_exp_of_sum, excel_exp_running, excel_exp_running_over,
    excel_geomean, excel_log, excel_log1p_times, excel_log10,
    excel_rlog1, excel_stirling_recurrence,
};

/// The CEILING and FLOOR family's 15-digit rounding of its quotient (dc-htmie).
mod round15;
pub(crate) use round15::{excel_x87_decimal_scale, excel_x87_round_15};

/// The Microsoft runtime's `pow` in portable Rust (dc-sbo).
mod crt_pow;
pub(crate) use crt_pow::crt_pow;

/// The Microsoft runtime's elementary functions in portable Rust (dc-twc).
mod crt_libm;
pub(crate) use crt_libm::{
    crt_atan2, crt_cos, crt_cosh, crt_exp, crt_hypot, crt_log, crt_log10, crt_sin, crt_sinh,
};

use soft87::{
    CW_PC64_RN as CW, Ext80, ext_abs, ext_chs, ext_from_f64 as load, ext_l2e, ext_lg2, ext_ln2,
    ext_one, ext_pi,
};

/// The x87 operations Excel's CRT sequences run, by backend: [`Soft`], the software x87 on every
/// target, and on x86_64 [`Hard`], the instructions themselves. Each sequence below is written
/// once over this trait; the entry points run [`Native`]. Loads, `FABS`, `FCHS` and the ROM
/// constants are bit operations both backends share ([`soft87`]).
pub(crate) trait Fpu {
    fn add(a: &Ext80, b: &Ext80, cw: u16) -> Ext80;
    fn sub(a: &Ext80, b: &Ext80, cw: u16) -> Ext80;
    fn mul(a: &Ext80, b: &Ext80, cw: u16) -> Ext80;
    fn div(a: &Ext80, b: &Ext80, cw: u16) -> Ext80;
    fn sqrt(x: &Ext80, cw: u16) -> Ext80;
    fn rndint(x: &Ext80, cw: u16) -> Ext80;
    fn scale(x: &Ext80, k: &Ext80, cw: u16) -> Ext80;
    fn prem1_quo(x: &Ext80, modulus: &Ext80, cw: u16) -> (Ext80, u8);
    fn f2xm1(x: &Ext80, cw: u16) -> Ext80;
    fn fyl2x(y: &Ext80, x: &Ext80, cw: u16) -> Ext80;
    fn fpatan(y: &Ext80, x: &Ext80, cw: u16) -> Ext80;
    fn tan(x: &Ext80, cw: u16) -> Ext80;
    /// `FSTP qword`.
    fn store(x: &Ext80, cw: u16) -> f64;
}

macro_rules! fpu_backend {
    ($backend:ident, exact: $($m:ident)::+, four: $($t:ident)::+) => {
        impl Fpu for $backend {
            fn add(a: &Ext80, b: &Ext80, cw: u16) -> Ext80 { $($m)::+::ext_add(a, b, cw) }
            fn sub(a: &Ext80, b: &Ext80, cw: u16) -> Ext80 { $($m)::+::ext_sub(a, b, cw) }
            fn mul(a: &Ext80, b: &Ext80, cw: u16) -> Ext80 { $($m)::+::ext_mul(a, b, cw) }
            fn div(a: &Ext80, b: &Ext80, cw: u16) -> Ext80 { $($m)::+::ext_div(a, b, cw) }
            fn sqrt(x: &Ext80, cw: u16) -> Ext80 { $($m)::+::ext_sqrt(x, cw) }
            fn rndint(x: &Ext80, cw: u16) -> Ext80 { $($m)::+::ext_rndint(x, cw) }
            fn scale(x: &Ext80, k: &Ext80, cw: u16) -> Ext80 { $($m)::+::ext_scale(x, k, cw) }
            fn prem1_quo(x: &Ext80, modulus: &Ext80, cw: u16) -> (Ext80, u8) {
                $($m)::+::ext_prem1_quo(x, modulus, cw)
            }
            fn f2xm1(x: &Ext80, cw: u16) -> Ext80 { $($t)::+::ext_f2xm1(x, cw) }
            fn fyl2x(y: &Ext80, x: &Ext80, cw: u16) -> Ext80 { $($t)::+::ext_fyl2x(y, x, cw) }
            fn fpatan(y: &Ext80, x: &Ext80, cw: u16) -> Ext80 { $($t)::+::ext_fpatan(y, x, cw) }
            fn tan(x: &Ext80, cw: u16) -> Ext80 { $($t)::+::ext_tan(x, cw) }
            fn store(x: &Ext80, cw: u16) -> f64 { $($m)::+::ext_to_f64(x, cw) }
        }
    };
}

// Two choices make a backend (owner, 2026-12-06; docs/design/x87-in-calc-func.md, "Backends"):
// where the exactly specified operations run (the hardware or the software x87: the same bits,
// different speed), and who answers the four instructions the manuals leave open (`F2XM1`,
// `FYL2X`, `FPATAN`, `FPTAN`): the processor itself, the software Intel model or the software
// AMD model. The build chooses the default and a call can ask for a vendor model, never by looking
// at the processor.

/// The software x87 with the exact value rounded once for the four: the reference the vendor
/// models are measured against. No processor answers exactly like this.
pub(crate) struct Soft;
fpu_backend!(Soft, exact: soft87, four: soft87);

/// Soft-Intel: the software x87, the four as Intel's processors answer ([`soft87::intel`]).
pub(crate) struct SoftIntel;
fpu_backend!(SoftIntel, exact: soft87, four: soft87::intel);

/// Soft-AMD: the software x87, the four as AMD's processors answer ([`soft87::amd`]).
pub(crate) struct SoftAmd;
fpu_backend!(SoftAmd, exact: soft87, four: soft87::amd);

/// The x87 instructions ([`x87::raw`]): the processor's own answer for everything.
#[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
pub(crate) struct Hard;
#[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
fpu_backend!(Hard, exact: x87::raw, four: x87::raw);

/// Hybrid-Intel: the hardware for the exactly specified operations, the software Intel model for
/// the four. Intel's bits on any x86_64 processor at close to hardware speed.
#[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
pub(crate) struct HybridIntel;
#[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
fpu_backend!(HybridIntel, exact: x87::raw, four: soft87::intel);

/// Hybrid-AMD: the hardware for the exactly specified operations, the software AMD model for the
/// four.
#[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
pub(crate) struct HybridAmd;
#[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
fpu_backend!(HybridAmd, exact: x87::raw, four: soft87::amd);

/// The backend the build chose, which answers a call under the default numeric mode; a call can
/// ask for a vendor model instead ([`Selected`]).
///
/// | Target | Features | Backend |
/// |---|---|---|
/// | x86 (64-bit and 32-bit) | none | [`Hard`]: the processor's own instructions, as Excel on that machine runs |
/// | x86 (64-bit and 32-bit) | `x87-amd` | [`HybridAmd`] |
/// | x86 (64-bit and 32-bit) | `x87-intel` | [`HybridIntel`] |
/// | x86 (64-bit and 32-bit) | `soft-x87` | [`SoftAmd`], or [`SoftIntel`] with `x87-intel` |
/// | wasm32, ARM, any other | none or `x87-amd` | [`SoftAmd`]: Excel's reference machine is AMD |
/// | wasm32, ARM, any other | `x87-intel` | [`SoftIntel`] |
///
/// With both vendor features on, `x87-amd` decides (features only add in Cargo).
#[cfg(all(
    any(target_arch = "x86", target_arch = "x86_64"),
    not(feature = "soft-x87"),
    not(feature = "x87-amd"),
    not(feature = "x87-intel")
))]
pub(crate) type Chosen = Hard;
#[cfg(all(any(target_arch = "x86", target_arch = "x86_64"), not(feature = "soft-x87"), feature = "x87-amd"))]
pub(crate) type Chosen = HybridAmd;
#[cfg(all(
    any(target_arch = "x86", target_arch = "x86_64"),
    not(feature = "soft-x87"),
    feature = "x87-intel",
    not(feature = "x87-amd")
))]
pub(crate) type Chosen = HybridIntel;
#[cfg(all(
    not(all(any(target_arch = "x86", target_arch = "x86_64"), not(feature = "soft-x87"))),
    any(feature = "x87-amd", not(feature = "x87-intel"))
))]
pub(crate) type Chosen = SoftAmd;
#[cfg(all(
    not(all(any(target_arch = "x86", target_arch = "x86_64"), not(feature = "soft-x87"))),
    feature = "x87-intel",
    not(feature = "x87-amd")
))]
pub(crate) type Chosen = SoftIntel;

/// What answers in the place of [`Chosen`] where the x87 instructions keep 53 bits ([`keeps_64_bits`]): the backend this
/// build would have on a processor without them.
#[cfg(any(feature = "x87-amd", not(feature = "x87-intel")))]
type InPlaceOfTheProcessor = SoftAmd;
#[cfg(all(feature = "x87-intel", not(feature = "x87-amd")))]
type InPlaceOfTheProcessor = SoftIntel;

/// Whether the machine's x87 instructions keep the 64 bits Excel's arithmetic needs. An Intel or AMD processor does, and
/// Rosetta on a Mac. Windows on an ARM processor runs programs for Intel with x87 registers of 53 bits (measured on
/// GitHub's `windows-11-arm`, 2026-12-28), so there the software x87 answers, as in a program built for ARM. Only Windows is
/// asked; elsewhere this is a constant.
#[cfg(all(windows, any(target_arch = "x86", target_arch = "x86_64"), not(feature = "soft-x87")))]
fn keeps_64_bits() -> bool {
    use std::sync::atomic::{AtomicU8, Ordering::Relaxed};
    static KEEPS: AtomicU8 = AtomicU8::new(0);
    match KEEPS.load(Relaxed) {
        0 => {
            // 1 + 2^-60 is a number of 61 bits. In 53 it is 1.
            let sum = x87::raw::ext_add(&load(1.0), &load(f64::from_bits(0x3c30_0000_0000_0000)), CW);
            let keeps = sum != load(1.0);
            KEEPS.store(if keeps { 1 } else { 2 }, Relaxed);
            keeps
        }
        known => known == 1,
    }
}

#[cfg(not(all(windows, any(target_arch = "x86", target_arch = "x86_64"), not(feature = "soft-x87"))))]
const fn keeps_64_bits() -> bool {
    true
}

/// The software backend that answers as [`Chosen`] does, for tests that run a chain on the
/// software x87 beside an entry point: the exact rounding on [`Hard`] (what those tests measure
/// there is the hardware against the exact rounding), the same vendor model on the Hybrid and
/// Soft backends (where the two can differ only in the exactly specified operations, never). So
/// such a test keeps its meaning while a vendor model learns (dc-gj1cr.11).
#[cfg(all(
    test,
    any(target_arch = "x86", target_arch = "x86_64"),
    not(feature = "soft-x87"),
    not(feature = "x87-amd"),
    not(feature = "x87-intel")
))]
pub(crate) type SoftTwin = Soft;
#[cfg(all(
    test,
    not(all(
        any(target_arch = "x86", target_arch = "x86_64"),
        not(feature = "soft-x87"),
        not(feature = "x87-amd"),
        not(feature = "x87-intel")
    )),
    any(feature = "x87-amd", not(feature = "x87-intel"))
))]
pub(crate) type SoftTwin = SoftAmd;
#[cfg(all(test, feature = "x87-intel", not(feature = "x87-amd")))]
pub(crate) type SoftTwin = SoftIntel;

thread_local! {
    /// Who answers the four in the call this thread is running: a vendor model, or [`Chosen`].
    static ANSWERING: core::cell::Cell<Option<ProcessorModel>> = const { core::cell::Cell::new(None) };
}

fn answering() -> Option<ProcessorModel> {
    crate::declared::uses(calc_catalogue::ContextFacility::NumericMode);
    ANSWERING.with(core::cell::Cell::get)
}

/// Sets who answers the four on this thread until it is dropped, which puts back who did before:
/// a call can run inside the call of a workbook that calculates as another processor.
pub(crate) struct AnsweringAs {
    before: Option<ProcessorModel>,
    /// Belongs to the thread it was made on.
    _thread: core::marker::PhantomData<*const ()>,
}

impl AnsweringAs {
    pub(crate) fn mode(mode: &NumericMode) -> Self {
        let model = match mode {
            NumericMode::Model(model) => Some(*model),
            NumericMode::Fast | NumericMode::Exact(_) => None,
        };
        Self { before: ANSWERING.with(|cell| cell.replace(model)), _thread: core::marker::PhantomData }
    }
}

impl Drop for AnsweringAs {
    fn drop(&mut self) {
        ANSWERING.with(|cell| cell.set(self.before));
    }
}

/// [`Chosen`], with the four answered by the vendor model the running call asks for
/// ([`AnsweringAs`], dc-vnkxi). The exactly specified operations have the same bits whoever is
/// asked, so they stay where the build runs them, unless the machine's x87 keeps too few bits
/// ([`keeps_64_bits`]).
pub(crate) struct Selected;

macro_rules! of_build {
    ($op:ident($($arg:expr),*)) => {
        if keeps_64_bits() { Chosen::$op($($arg),*) } else { InPlaceOfTheProcessor::$op($($arg),*) }
    };
}

macro_rules! of_selected {
    ($op:ident($($arg:expr),*)) => {
        match answering() {
            None => of_build!($op($($arg),*)),
            Some(ProcessorModel::Intel) => SoftIntel::$op($($arg),*),
            Some(ProcessorModel::Amd) => SoftAmd::$op($($arg),*),
        }
    };
}

impl Fpu for Selected {
    fn add(a: &Ext80, b: &Ext80, cw: u16) -> Ext80 { of_build!(add(a, b, cw)) }
    fn sub(a: &Ext80, b: &Ext80, cw: u16) -> Ext80 { of_build!(sub(a, b, cw)) }
    fn mul(a: &Ext80, b: &Ext80, cw: u16) -> Ext80 { of_build!(mul(a, b, cw)) }
    fn div(a: &Ext80, b: &Ext80, cw: u16) -> Ext80 { of_build!(div(a, b, cw)) }
    fn sqrt(x: &Ext80, cw: u16) -> Ext80 { of_build!(sqrt(x, cw)) }
    fn rndint(x: &Ext80, cw: u16) -> Ext80 { of_build!(rndint(x, cw)) }
    fn scale(x: &Ext80, k: &Ext80, cw: u16) -> Ext80 { of_build!(scale(x, k, cw)) }
    fn prem1_quo(x: &Ext80, modulus: &Ext80, cw: u16) -> (Ext80, u8) { of_build!(prem1_quo(x, modulus, cw)) }
    fn f2xm1(x: &Ext80, cw: u16) -> Ext80 { of_selected!(f2xm1(x, cw)) }
    fn fyl2x(y: &Ext80, x: &Ext80, cw: u16) -> Ext80 { of_selected!(fyl2x(y, x, cw)) }
    fn fpatan(y: &Ext80, x: &Ext80, cw: u16) -> Ext80 { of_selected!(fpatan(y, x, cw)) }
    fn tan(x: &Ext80, cw: u16) -> Ext80 { of_selected!(tan(x, cw)) }
    fn store(x: &Ext80, cw: u16) -> f64 { of_build!(store(x, cw)) }
}

/// The backend the entry points run, counted under the `x87-count` feature (dc-xado4).
#[cfg(not(feature = "x87-count"))]
pub(crate) type Native = Selected;
#[cfg(feature = "x87-count")]
pub(crate) type Native = Counting<Selected>;

/// The chosen backend's name, for reports: the operations' side, then who answers the four.
pub(crate) fn backend_name() -> &'static str {
    let hard_exact = cfg!(all(any(target_arch = "x86", target_arch = "x86_64"), not(feature = "soft-x87"))) && keeps_64_bits();
    let amd = cfg!(feature = "x87-amd");
    let intel = cfg!(feature = "x87-intel") && !amd;
    match (hard_exact, amd, intel) {
        (true, false, false) => "hard",
        (true, true, _) => "hybrid-amd",
        (true, false, true) => "hybrid-intel",
        (false, _, true) => "soft-intel",
        (false, _, false) => "soft-amd",
    }
}

/// How many times each operation ran on this thread through a [`Counting`] backend.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub(crate) struct FpuCounts {
    pub(crate) add: u64,
    pub(crate) sub: u64,
    pub(crate) mul: u64,
    pub(crate) div: u64,
    pub(crate) sqrt: u64,
    pub(crate) rndint: u64,
    pub(crate) scale: u64,
    pub(crate) prem1: u64,
    pub(crate) f2xm1: u64,
    pub(crate) fyl2x: u64,
    pub(crate) fpatan: u64,
    pub(crate) fptan: u64,
    pub(crate) store: u64,
}

impl FpuCounts {
    /// Calls of the four instructions the vendors answer differently.
    pub(crate) fn four(&self) -> u64 {
        self.f2xm1 + self.fyl2x + self.fpatan + self.fptan
    }

    /// Calls of the exactly specified operations and stores.
    pub(crate) fn exact(&self) -> u64 {
        self.add
            + self.sub
            + self.mul
            + self.div
            + self.sqrt
            + self.rndint
            + self.scale
            + self.prem1
            + self.store
    }
}

/// One of the four, as a [`Counting`] backend recorded it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Four {
    F2xm1,
    Fyl2x,
    Fpatan,
    Fptan,
}

/// One recorded call of one of the four: the operands in stack order (`ST(1)`, then `ST(0)`; a
/// one-operand instruction has no `ST(1)`) and the result.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct FourCall {
    pub(crate) instruction: Four,
    pub(crate) st1: Option<Ext80>,
    pub(crate) st0: Ext80,
    pub(crate) result: Ext80,
}

/// The most calls of the four one thread keeps between two [`take_four_calls`].
const FOUR_CALLS_KEPT: usize = 4096;

thread_local! {
    static FPU_COUNTS: core::cell::Cell<FpuCounts> = const { core::cell::Cell::new(FpuCounts {
        add: 0, sub: 0, mul: 0, div: 0, sqrt: 0, rndint: 0, scale: 0, prem1: 0,
        f2xm1: 0, fyl2x: 0, fpatan: 0, fptan: 0, store: 0,
    }) };
    static FOUR_CALLS: core::cell::RefCell<Vec<FourCall>> = const { core::cell::RefCell::new(Vec::new()) };
}

/// This thread's counts since the last call, which are then reset.
pub(crate) fn take_counts() -> FpuCounts {
    FPU_COUNTS.with(|c| c.replace(FpuCounts::default()))
}

/// This thread's recorded calls of the four since the last call (the first 4,096), then cleared.
pub(crate) fn take_four_calls() -> Vec<FourCall> {
    FOUR_CALLS.with(|c| core::mem::take(&mut *c.borrow_mut()))
}

fn counted(bump: impl FnOnce(&mut FpuCounts)) {
    FPU_COUNTS.with(|c| {
        let mut counts = c.get();
        bump(&mut counts);
        c.set(counts);
    });
}

fn recorded(instruction: Four, st1: Option<&Ext80>, st0: &Ext80, result: Ext80) -> Ext80 {
    FOUR_CALLS.with(|c| {
        let mut calls = c.borrow_mut();
        if calls.len() < FOUR_CALLS_KEPT {
            calls.push(FourCall {
                instruction,
                st1: st1.copied(),
                st0: *st0,
                result,
            });
        }
    });
    result
}

/// Any backend, with every operation counted per thread and the calls of the four recorded with
/// their operands (dc-xado4: which functions reach the four, how often, with what). The answers
/// are the wrapped backend's.
pub(crate) struct Counting<F>(core::marker::PhantomData<F>);

impl<F: Fpu> Fpu for Counting<F> {
    fn add(a: &Ext80, b: &Ext80, cw: u16) -> Ext80 {
        counted(|c| c.add += 1);
        F::add(a, b, cw)
    }
    fn sub(a: &Ext80, b: &Ext80, cw: u16) -> Ext80 {
        counted(|c| c.sub += 1);
        F::sub(a, b, cw)
    }
    fn mul(a: &Ext80, b: &Ext80, cw: u16) -> Ext80 {
        counted(|c| c.mul += 1);
        F::mul(a, b, cw)
    }
    fn div(a: &Ext80, b: &Ext80, cw: u16) -> Ext80 {
        counted(|c| c.div += 1);
        F::div(a, b, cw)
    }
    fn sqrt(x: &Ext80, cw: u16) -> Ext80 {
        counted(|c| c.sqrt += 1);
        F::sqrt(x, cw)
    }
    fn rndint(x: &Ext80, cw: u16) -> Ext80 {
        counted(|c| c.rndint += 1);
        F::rndint(x, cw)
    }
    fn scale(x: &Ext80, k: &Ext80, cw: u16) -> Ext80 {
        counted(|c| c.scale += 1);
        F::scale(x, k, cw)
    }
    fn prem1_quo(x: &Ext80, modulus: &Ext80, cw: u16) -> (Ext80, u8) {
        counted(|c| c.prem1 += 1);
        F::prem1_quo(x, modulus, cw)
    }
    fn f2xm1(x: &Ext80, cw: u16) -> Ext80 {
        counted(|c| c.f2xm1 += 1);
        recorded(Four::F2xm1, None, x, F::f2xm1(x, cw))
    }
    fn fyl2x(y: &Ext80, x: &Ext80, cw: u16) -> Ext80 {
        counted(|c| c.fyl2x += 1);
        recorded(Four::Fyl2x, Some(y), x, F::fyl2x(y, x, cw))
    }
    fn fpatan(y: &Ext80, x: &Ext80, cw: u16) -> Ext80 {
        counted(|c| c.fpatan += 1);
        recorded(Four::Fpatan, Some(y), x, F::fpatan(y, x, cw))
    }
    fn tan(x: &Ext80, cw: u16) -> Ext80 {
        counted(|c| c.fptan += 1);
        recorded(Four::Fptan, None, x, F::tan(x, cw))
    }
    fn store(x: &Ext80, cw: u16) -> f64 {
        counted(|c| c.store += 1);
        F::store(x, cw)
    }
}

/// `FPATAN(x, 1)`.
fn atan_with<F: Fpu>(x: f64) -> f64 {
    F::store(&F::fpatan(&load(x), &ext_one(), CW), CW)
}

/// ATAN2's quadrant adjustment. Both operands of the PC64 sum are binary64.
fn atan_plus_with<F: Fpu>(ratio: f64, addend: f64) -> f64 {
    binary_with::<F>(F::add, atan_reduced_with::<F>(ratio), addend)
}

/// For `|x| > 1`: `pi/2 - FPATAN(1, |x|)` in the registers, the sign of `x` after the store.
fn atan_reduced_with<F: Fpu>(x: f64) -> f64 {
    let magnitude = x.abs();
    if magnitude <= 1.0 {
        return atan_with::<F>(x);
    }
    let angle = F::fpatan(&ext_one(), &load(magnitude), CW);
    let half_pi = F::div(&ext_pi(), &load(2.0), CW);
    F::store(&F::sub(&half_pi, &angle, CW), CW).copysign(x)
}

/// One x87 operation on two binary64 operands at PC=64, then the binary64 store.
fn binary_with<F: Fpu>(op: fn(&Ext80, &Ext80, u16) -> Ext80, a: f64, b: f64) -> f64 {
    F::store(&op(&load(a), &load(b), CW), CW)
}

/// Shared 8087 `FPTAN` circular chain for [`excel_sin`] (`cos = false`) and [`excel_cos`] (`cos = true`):
/// `FPREM1(|x|, FLDPI/2)` reduces into `|r| <= pi/4`; `t = FPTAN(r)`, `sq = t^2`, `den = 1 + sq`;
/// sine leg takes `sign(t) * sqrt(sq / den)` and cosine leg takes `sqrt(1 / den)` at PC=64.
fn sincos_with<F: Fpu>(x: f64, cos: bool) -> f64 {
    let minus_one = ext_chs(&ext_one(), CW);
    let pi_half = F::scale(&ext_pi(), &minus_one, CW);
    let xa = ext_abs(&load(x), CW);
    let (r, q) = F::prem1_quo(&xa, &pi_half, CW);
    let t = F::tan(&r, CW);
    let sq = F::mul(&t, &t, CW);
    let den = F::add(&ext_one(), &sq, CW);
    let k = (q.wrapping_add(u8::from(cos))) & 3;
    let mut v = if k & 1 == 0 {
        let mut s = F::sqrt(&F::div(&sq, &den, CW), CW);
        if t.0[9] & 0x80 != 0 {
            s = ext_chs(&s, CW);
        }
        s
    } else {
        F::sqrt(&F::div(&ext_one(), &den, CW), CW)
    };
    if (k & 2 != 0) ^ (!cos && x.is_sign_negative()) {
        v = ext_chs(&v, CW);
    }
    F::store(&v, CW)
}

fn sin_with<F: Fpu>(x: f64) -> f64 {
    sincos_with::<F>(x, false)
}

fn cos_with<F: Fpu>(x: f64) -> f64 {
    sincos_with::<F>(x, true)
}

/// The TAN chain: `FPREM1(x, FLDPI/2)`, `FPTAN`, and `-1/tan(r)` on odd quadrants.
fn tan_with<F: Fpu>(x: f64) -> f64 {
    let minus_one = ext_chs(&ext_one(), CW);
    let pi_half = F::scale(&ext_pi(), &minus_one, CW);
    let (r, q) = F::prem1_quo(&load(x), &pi_half, CW);
    let t = F::tan(&r, CW);
    let v = if q & 1 == 0 {
        t
    } else {
        ext_chs(&F::div(&ext_one(), &t, CW), CW)
    };
    F::store(&v, CW)
}

/// A polynomial, its coefficients in ascending degree, with each product and each sum stored from the x87.
pub(crate) fn excel_stored_horner(x: f64, coefficients: impl DoubleEndedIterator<Item = f64> + Clone) -> f64 {
    stored_horner::<Native>(x, coefficients)
}

/// [`excel_stored_horner`] on one backend: where it is sure without the x87, all give the same.
fn stored_horner<F: Fpu>(x: f64, coefficients: impl DoubleEndedIterator<Item = f64> + Clone) -> f64 {
    #[cfg(not(feature = "x87-count"))]
    if let Some(value) = sure::polynomial(x, coefficients.clone()) {
        return value;
    }
    stored_steps::<F>(x, coefficients)
}

/// Store both the product and the sum at each step, including when the x87 rounds the product twice.
fn stored_steps<F: Fpu>(x: f64, mut coefficients: impl DoubleEndedIterator<Item = f64>) -> f64 {
    let mut value = coefficients.next_back().expect("nonempty polynomial");
    for coefficient in coefficients.rev() {
        let product = F::store(&F::mul(&load(x), &load(value), CW), CW);
        value = F::store(&F::add(&load(coefficient), &load(product), CW), CW);
    }
    value
}

/// Excel `GAMMALN` / `GAMMALN.PRECISE` positive-argument kernel (W109 G3-02).
/// Distinct from the shared internal `lgamma`; only the published GAMMALN
/// surfaces route here.
mod gammaln;
pub(crate) mod sure;
pub(crate) use gammaln::{gamma_excel, gamma_from_reflection, gammaln_excel};

const EXP_TABLE_BITS: u32 = 7;
const N_EXP: u64 = 1 << EXP_TABLE_BITS; // 128
const LOG_TABLE_BITS: u32 = 7;
const N_LOG: u64 = 1 << LOG_TABLE_BITS; // 128
const OFF: u64 = 0x3fe6000000000000;

#[inline]
fn asuint64(f: f64) -> u64 {
    f.to_bits()
}
#[inline]
fn asdouble(i: u64) -> f64 {
    f64::from_bits(i)
}
#[inline]
fn top12(x: f64) -> u32 {
    (asuint64(x) >> 52) as u32
}
#[inline]
fn top16(x: f64) -> u32 {
    (asuint64(x) >> 48) as u32
}

// exp poly coefficient aliases: poly[5 - EXP_POLY_ORDER=0..], EXP_POLY_ORDER=5.
// C2 = poly[0], C3 = poly[1], C4 = poly[2], C5 = poly[3].
#[inline]
fn c2() -> f64 {
    EXP_POLY[0]
}
#[inline]
fn c3() -> f64 {
    EXP_POLY[1]
}
#[inline]
fn c4() -> f64 {
    EXP_POLY[2]
}
#[inline]
fn c5() -> f64 {
    EXP_POLY[3]
}

/// Handle results that may overflow/underflow (subnormal range): Arm's `specialcase`
/// (`math/exp.c`), with the errno-only `check_oflow/uflow` tails reduced to identity (they do
/// not change the returned value).
#[inline]
fn specialcase(tmp: f64, mut sbits: u64, ki: u64) -> f64 {
    let scale: f64;
    let mut y: f64;
    if (ki & 0x80000000) == 0 {
        // k > 0, exponent of scale might have overflowed by <= 460.
        sbits = sbits.wrapping_sub(1009u64 << 52);
        scale = asdouble(sbits);
        y = f64::from_bits(0x7f00000000000000) /* 0x1p1009 */ * (scale + scale * tmp);
        return y;
    }
    // k < 0, need special care in the subnormal range.
    sbits = sbits.wrapping_add(1022u64 << 52);
    scale = asdouble(sbits);
    y = scale + scale * tmp;
    if y < 1.0 {
        // Round y to the right precision before scaling into subnormal range
        // to avoid double rounding.
        let hi: f64;
        let mut lo: f64;
        lo = scale - y + scale * tmp;
        hi = 1.0 + y;
        lo = 1.0 - hi + y + lo;
        y = (hi + lo) - 1.0;
        // Avoid -0.0 with downward rounding (WANT_ROUNDING).
        if y == 0.0 {
            y = 0.0;
        }
    }
    y = f64::from_bits(0x0010000000000000) /* 0x1p-1022 */ * y;
    y
}

/// Excel's internal expm1 (W109 identification, 17,992/18,000 on the
/// EXPON/GAMMA.DIST-a=1 windows): msvcr100 exports no C99 `expm1`, so Excel
/// builds it from its own primitives via Kahan's cancellation-free correction
/// in DOUBLE arithmetic — `u = exp(t)` (the x87 chain, RN53); `t` when
/// `u == 1`; `(u-1)*t/ln(u)` for `|t| < 1` (ln = the fyl2x chain, == CR on
/// everything probed); plain `u - 1` otherwise. The numerator is one double
/// product, then the divide (alternate orderings refuted at 82.9%/84.9%).
pub(crate) fn excel_expm1_internal(t: f64) -> f64 {
    expm1_internal_graph(t, false)
}

/// The same cancellation correction with each arithmetic assignment stored from x87 PC64.
/// EXPON.DIST's recorded rows distinguish both the numerator product and the final division
/// from binary64 arithmetic; its density also stores the rate product through x87.
pub(crate) fn excel_expm1_spilled(t: f64) -> f64 {
    expm1_internal_graph(t, true)
}

fn expm1_internal_graph(t: f64, spilled: bool) -> f64 {
    // Up to and including DBL_EPSILON the answer is t, where u == 1 alone would run the correction
    // on 1.1e-16 to 2.2e-16: consecutive doubles around 2^-52 show the edge through SINH, the last t
    // at 2^-52 itself, the correction's alternating unit from the next double up.
    if t.abs() <= f64::EPSILON {
        return t;
    }
    let u = excel_exp(t);
    let difference = if spilled {
        excel_x87_sub(u, 1.0)
    } else {
        u - 1.0
    };
    if t.abs() < 1.0 {
        if spilled {
            excel_x87_div(excel_x87_mul(difference, t), excel_log(u))
        } else {
            difference * t / excel_log(u)
        }
    } else {
        difference
    }
}

/// Portable faithful (`~0.502` ULP) double-precision `e^x` — Arm optimized-routines' `exp`
/// without fused multiply-add: a correctly-rounded reference in tests and the deterministic substrate the
/// financial family composes against (W108 Bead C, pending its x87 migration).
pub(crate) fn exp_portable(x: f64) -> f64 {
    let mut abstop: u32 = top12(x) & 0x7ff;

    // 0x1p-54 top12, 512.0 top12
    let t_2m54 = top12(f64::from_bits(0x3c90000000000000)); // 0x1p-54
    let t_512 = top12(512.0);
    if abstop.wrapping_sub(t_2m54) >= t_512.wrapping_sub(t_2m54) {
        if abstop.wrapping_sub(t_2m54) >= 0x80000000 {
            // Avoid spurious underflow for tiny x. 0 is common input.
            return 1.0 + x;
        }
        if abstop >= top12(1024.0) {
            if asuint64(x) == asuint64(f64::NEG_INFINITY) {
                return 0.0;
            }
            if abstop >= top12(f64::INFINITY) {
                return 1.0 + x;
            }
            if asuint64(x) >> 63 != 0 {
                return 0.0; // __math_uflow
            } else {
                return f64::INFINITY; // __math_oflow
            }
        }
        // Large x is special cased below.
        abstop = 0;
    }

    // exp(x) = 2^(k/N) * exp(r)
    let z = EXP_INVLN2N * x;
    // !TOINT_INTRINSICS path
    let kd0 = z + EXP_SHIFT;
    let ki = asuint64(kd0);
    let kd = kd0 - EXP_SHIFT;

    let r = x + kd * EXP_NEGLN2HIN + kd * EXP_NEGLN2LON;
    let idx = (2 * (ki % N_EXP)) as usize;
    let top = ki << (52 - EXP_TABLE_BITS);
    let tail = asdouble(EXP_TAB[idx]);
    let sbits = EXP_TAB[idx + 1].wrapping_add(top);
    let r2 = r * r;
    let tmp = tail + r + r2 * (c2() + r * c3()) + r2 * r2 * (c4() + r * c5());
    if abstop == 0 {
        return specialcase(tmp, sbits, ki);
    }
    let scale = asdouble(sbits);
    scale + scale * tmp
}

/// The raw CRT `pow` chain `exp(RN53(RN64(y · ln x)))` with NO special cases —
/// the distribution-substrate pow (W109 lane 1). Site-proven: BINOM `q^n`
/// (b24 11,045/11,045), WEIBULL cdf/pdf pow sites (b24+b27 all blocks 100%,
/// b27D product-staging discriminator 113/113 for the double-rounded product,
/// no `y == 0.5 → sqrt` and no integer-exponent shortcut at these sites).
/// `y` may be negative or zero (`exp(0·ln x) = 1` exactly, as Excel's chain).
/// `base` must be finite and `> 0`.
pub(crate) fn excel_pow_chain(base: f64, exp: f64) -> f64 {
    let t = excel_x87_mul(exp, excel_log(base)); // RN53(RN64(exp * ln base))
    excel_exp(t)
}

/// Excel `SIN` — bit-exact to 64-bit Excel on `x86_64` (dc-j9k.87 / cb16, Excel 16.0.20527.20196):
/// runs the shared 8087 `FPTAN` quadrant routine ([`sincos_with`]) under `CW = 0x133F` (`PC=64`,
/// RN-even): `FPREM1(|x|, FLDPI/2)`, `t = FPTAN(r)`, `sq = t^2`, `den = 1 + sq`, sine leg
/// `sign(t) * sqrt(sq / den)` on even quadrants and cosine leg `sqrt(1 / den)` on odd quadrants,
/// then quadrant and input-sign fixup before the single binary64 store.
pub(crate) fn excel_sin(x: f64) -> f64 {
    if !x.is_finite() {
        return f64::NAN;
    }
    sin_with::<Native>(x)
}

/// Excel `COS` — bit-exact to 64-bit Excel on `x86_64` (dc-j9k.87 / cb16, Excel 16.0.20527.20196):
/// `|x| < 2^-26` publishes `1.0` directly (`2^-26` itself takes the chain). Otherwise runs the
/// shared 8087 `FPTAN` quadrant routine ([`sincos_with`]) shifted by one quadrant (`k = (q + 1) & 3`):
/// cosine leg `sqrt(1 / (1 + t^2))` on even quadrants and sine leg `sign(t) * sqrt(t^2 / (1 + t^2))`
/// on odd quadrants, in continuous x87 PC64/RN arithmetic before the single binary64 store.
pub(crate) fn excel_cos(x: f64) -> f64 {
    if !x.is_finite() {
        return f64::NAN;
    }
    if x.abs() < f64::from_bits(0x3E50000000000000) {
        // 2^-26
        return 1.0;
    }
    cos_with::<Native>(x)
}

/// Excel `TAN` — bit-exact on `x86_64` (W109 G4-01, 1020/1020): the TAN
/// π/2-quadrant chain — `FPREM1(x, FLDPI/2)`, `FPTAN` on the residue, and on
/// odd quadrants `-1/tan(r)` with the reciprocal taken in EXTENDED before the
/// single binary64 store.
pub(crate) fn excel_tan(x: f64) -> f64 {
    if !x.is_finite() {
        return f64::NAN;
    }
    tan_with::<Native>(x)
}

/// `RN53(RN64(a + b))` — the x87 double-rounded sum of Excel's legacy
/// x87-compiled function bodies (W109: XNPV's `1 + rate` and running-total
/// accumulation; dc-6qki: the worksheet `+` and SUM's running total). Bit-exact to 64-bit Excel
/// on `x86_64`; elsewhere the same operation in the software x87.
pub(crate) fn excel_x87_add(a: f64, b: f64) -> f64 {
    #[cfg(all(
        any(target_arch = "x86", target_arch = "x86_64"),
        not(feature = "soft-x87"),
        not(feature = "x87-count")
    ))]
    {
        if keeps_64_bits() { x87::add(a, b) } else { binary_with::<Native>(Native::add, a, b) }
    }
    #[cfg(not(all(
        any(target_arch = "x86", target_arch = "x86_64"),
        not(feature = "soft-x87"),
        not(feature = "x87-count")
    )))]
    {
        binary_with::<Native>(Native::add, a, b)
    }
}

/// `RN53(RN64(a - b))` — the x87 double-rounded difference (W109: NPER's
/// numerator). Bit-exact to 64-bit Excel on `x86_64`.
pub(crate) fn excel_x87_sub(a: f64, b: f64) -> f64 {
    #[cfg(all(
        any(target_arch = "x86", target_arch = "x86_64"),
        not(feature = "soft-x87"),
        not(feature = "x87-count")
    ))]
    {
        if keeps_64_bits() { x87::sub(a, b) } else { binary_with::<Native>(Native::sub, a, b) }
    }
    #[cfg(not(all(
        any(target_arch = "x86", target_arch = "x86_64"),
        not(feature = "soft-x87"),
        not(feature = "x87-count")
    )))]
    {
        binary_with::<Native>(Native::sub, a, b)
    }
}

/// `RN53(RN64(a * b))` — the x87 double-rounded product as a `pub(crate)`
/// spill-loop helper (the same op `POWER` uses internally via [`x87::mul`]).
pub(crate) fn excel_x87_mul(a: f64, b: f64) -> f64 {
    #[cfg(all(
        any(target_arch = "x86", target_arch = "x86_64"),
        not(feature = "soft-x87"),
        not(feature = "x87-count")
    ))]
    {
        if keeps_64_bits() { x87::mul(a, b) } else { binary_with::<Native>(Native::mul, a, b) }
    }
    #[cfg(not(all(
        any(target_arch = "x86", target_arch = "x86_64"),
        not(feature = "soft-x87"),
        not(feature = "x87-count")
    )))]
    {
        binary_with::<Native>(Native::mul, a, b)
    }
}

/// `RN53(RN64(RN64(a * b) + c))`: carry the PC64 product into the sum,
/// then store once to binary64. Both x87 operations use the same backend
/// on native and portable targets, with no binary64 store between them.
pub(crate) fn excel_x87_mul_add(a: f64, b: f64, c: f64) -> f64 {
    let product = Native::mul(&load(a), &load(b), CW);
    Native::store(&Native::add(&product, &load(c), CW), CW)
}

/// `RN53(RN64(RN64(a * b) / c))`: the product kept in the register for the quotient, one store,
/// so a product past the double range whose quotient is in it stays finite (DURATION's coupon
/// per period, `100 * coupon / frequency`).
pub(crate) fn excel_x87_mul_div(a: f64, b: f64, c: f64) -> f64 {
    let product = Native::mul(&load(a), &load(b), CW);
    Native::store(&Native::div(&product, &load(c), CW), CW)
}

/// `floor(25 (max - min) / min)` with the difference, product and quotient kept in the x87
/// registers (PC64) and the floor taken there (`FRNDINT` rounding down), stored once: the bin count
/// of FORECAST.ETS's interval histogram (dc-d53zp).
pub(crate) fn excel_x87_bin_floor(maximum: f64, minimum: f64) -> f64 {
    const CW_PC64_DOWN: u16 = CW | 0x0400;
    let difference = Native::sub(&load(maximum), &load(minimum), CW);
    let scaled = Native::mul(&difference, &load(25.0), CW);
    let quotient = Native::div(&scaled, &load(minimum), CW);
    Native::store(&Native::rndint(&quotient, CW_PC64_DOWN), CW)
}

/// `RN53(RN64(RN64(a - b) - c))`: both differences in the register, one store to binary64.
pub(crate) fn excel_x87_sub_sub(a: f64, b: f64, c: f64) -> f64 {
    let first = Native::sub(&load(a), &load(b), CW);
    Native::store(&Native::sub(&first, &load(c), CW), CW)
}

/// `10^k` as Excel's x87 integer power forms it: right-to-left binary exponentiation with every
/// product at precision 64, stored once to binary64. It is the correctly rounded power for every
/// `k` in 1..=308 except 126, where it is one ULP above (live Excel 20430, DOLLARDE and DOLLARFR
/// scale, 308 exponents, dc-j9k.361/.363/.364).
pub(crate) fn excel_x87_pow10(k: u32) -> f64 {
    let mut result = load(1.0);
    let mut square = load(10.0);
    let mut rest = k;
    while rest != 0 {
        if rest & 1 == 1 {
            result = Native::mul(&result, &square, CW);
        }
        rest >>= 1;
        if rest != 0 {
            square = Native::mul(&square, &square, CW);
        }
    }
    Native::store(&result, CW)
}

/// `RN53(RN64(a / b))` — the x87 double-rounded quotient (W109: XNPV's
/// per-term `value / pow`). Bit-exact to 64-bit Excel on `x86_64`.
pub(crate) fn excel_x87_div(a: f64, b: f64) -> f64 {
    #[cfg(all(
        any(target_arch = "x86", target_arch = "x86_64"),
        not(feature = "soft-x87"),
        not(feature = "x87-count")
    ))]
    {
        if keeps_64_bits() { x87::div(a, b) } else { binary_with::<Native>(Native::div, a, b) }
    }
    #[cfg(not(all(
        any(target_arch = "x86", target_arch = "x86_64"),
        not(feature = "soft-x87"),
        not(feature = "x87-count")
    )))]
    {
        binary_with::<Native>(Native::div, a, b)
    }
}

/// `RN53(RN64(1.0 / x))` — the x87 double-rounded reciprocal Excel uses to stage
/// `POWER(x, y)` for `y < 0` (positive power, stored to `binary64`, then one
/// reciprocal). Bit-exact to 64-bit Excel on `x86_64`.
pub(crate) fn excel_x87_recip(x: f64) -> f64 {
    #[cfg(all(
        any(target_arch = "x86", target_arch = "x86_64"),
        not(feature = "soft-x87"),
        not(feature = "x87-count")
    ))]
    {
        if keeps_64_bits() { x87::recip(x) } else { binary_with::<Native>(Native::div, 1.0, x) }
    }
    #[cfg(not(all(
        any(target_arch = "x86", target_arch = "x86_64"),
        not(feature = "soft-x87"),
        not(feature = "x87-count")
    )))]
    {
        binary_with::<Native>(Native::div, 1.0, x)
    }
}

/// Direct public FPATAN operation retained for separately characterized callers
/// and research comparisons. W111's ATAN and revised imaginary-family callers
/// use the magnitude-reduced graph below.
pub(crate) fn excel_atan(x: f64) -> f64 {
    // FPATAN is one of the four: the processor answers it only where no vendor model is asked for.
    #[cfg(all(
        any(target_arch = "x86", target_arch = "x86_64"),
        not(feature = "soft-x87"),
        not(feature = "x87-amd"),
        not(feature = "x87-intel"),
        not(feature = "x87-count")
    ))]
    {
        if answering().is_some() || !keeps_64_bits() { atan_with::<Native>(x) } else { x87::atan(x) }
    }
    #[cfg(not(all(
        any(target_arch = "x86", target_arch = "x86_64"),
        not(feature = "soft-x87"),
        not(feature = "x87-amd"),
        not(feature = "x87-intel"),
        not(feature = "x87-count")
    )))]
    {
        atan_with::<Native>(x)
    }
}

/// `ATAN(ratio) + addend` with the sum formed in the register (see [`atan_plus_with`]).
pub(crate) fn excel_atan_plus(ratio: f64, addend: f64) -> f64 {
    atan_plus_with::<Native>(ratio, addend)
}

/// Magnitude-reduced ATAN graph characterized by W111 live observations.
pub(crate) fn excel_atan_reduced(x: f64) -> f64 {
    // FPATAN is one of the four: the processor answers it only where no vendor model is asked for.
    #[cfg(all(
        any(target_arch = "x86", target_arch = "x86_64"),
        not(feature = "soft-x87"),
        not(feature = "x87-amd"),
        not(feature = "x87-intel"),
        not(feature = "x87-count")
    ))]
    {
        if answering().is_some() || !keeps_64_bits() { atan_reduced_with::<Native>(x) } else { x87::atan_reduced(x) }
    }
    #[cfg(not(all(
        any(target_arch = "x86", target_arch = "x86_64"),
        not(feature = "soft-x87"),
        not(feature = "x87-amd"),
        not(feature = "x87-intel"),
        not(feature = "x87-count")
    )))]
    {
        atan_reduced_with::<Native>(x)
    }
}

/// Portable faithful (`~0.507` ULP) double-precision `ln(x)` — Arm optimized-routines' `log`
/// without fused multiply-add: a correctly-rounded reference in tests and the deterministic substrate the
/// financial family composes against (W108 Bead C, pending its x87 migration).
pub(crate) fn log_portable(x: f64) -> f64 {
    let ix = asuint64(x);
    let top = top16(x);

    // Close-to-1.0 fast path.
    let lo_b = asuint64(1.0 - f64::from_bits(0x3fb0000000000000)); // 1.0 - 0x1p-4
    let hi_b = asuint64(1.0 + f64::from_bits(0x3fb0900000000000)); // 1.0 + 0x1.09p-4
    if ix.wrapping_sub(lo_b) < hi_b.wrapping_sub(lo_b) {
        // Fix sign of zero with downward rounding when x==1.
        if ix == asuint64(1.0) {
            return 0.0;
        }
        let r = x - 1.0;
        let r2 = r * r;
        let r3 = r * r2;
        let b = &LOG_POLY1;
        let mut y = r3
            * (b[1]
                + r * b[2]
                + r2 * b[3]
                + r3 * (b[4]
                    + r * b[5]
                    + r2 * b[6]
                    + r3 * (b[7] + r * b[8] + r2 * b[9] + r3 * b[10])));
        let w = r * f64::from_bits(0x41a0000000000000); // 0x1p27
        let rhi = r + w - w;
        let rlo = r - rhi;
        let w2 = rhi * rhi * b[0]; // b[0] == -0.5
        let hi = r + w2;
        let mut lo = r - hi + w2;
        lo += b[0] * rlo * (rhi + r);
        y += lo;
        y += hi;
        return y;
    }

    let mut ix = ix;
    if top.wrapping_sub(0x0010) >= 0x7ff0 - 0x0010 {
        // x < 0x1p-1022 or inf or nan.
        if ix.wrapping_mul(2) == 0 {
            return f64::NEG_INFINITY; // __math_divzero
        }
        if ix == asuint64(f64::INFINITY) {
            return x; // log(inf) == inf
        }
        if (top & 0x8000) != 0 || (top & 0x7ff0) == 0x7ff0 {
            return (x - x) / (x - x); // __math_invalid -> NaN
        }
        // subnormal, normalize
        ix = asuint64(x * f64::from_bits(0x4330000000000000)); // 0x1p52
        ix = ix.wrapping_sub(52u64 << 52);
    }

    let (hi, lo_rest) = log_general_hi_lo(ix);
    hi + lo_rest
}

/// Internal: the main `__log` table path, returning the result as an unrounded
/// (hi, lo_rest) pair such that `log(x) == hi + lo_rest` (before final rounding).
/// `ix` is `asuint64(x)` for a NORMAL, positive x already outside the close-to-1
/// window (subnormals must be pre-normalized by the caller as in `excel_log`).
/// Exposing the split lets `excel_log1p` inject the `1+x` compensation term
/// into `lo_rest` and round only once.
#[inline]
fn log_general_hi_lo(ix: u64) -> (f64, f64) {
    let tmp = ix.wrapping_sub(OFF);
    let i = ((tmp >> (52 - LOG_TABLE_BITS)) % N_LOG) as usize;
    let k = (tmp as i64) >> 52; // arithmetic shift
    let iz = ix.wrapping_sub(tmp & (0xfffu64 << 52));
    let (invc, logc) = LOG_TAB[i];
    let z = asdouble(iz);

    // no-FMA path: r = (z - chi - clo) * invc
    let (chi, clo) = LOG_TAB2[i];
    let r = (z - chi - clo) * invc;
    let kd = k as f64;

    let w = kd * LOG_LN2HI + logc;
    let hi = w + r;
    let lo = w - hi + r + kd * LOG_LN2LO;

    let r2 = r * r;
    let a = &LOG_POLY;
    // lo_rest = lo + polynomial (everything except the dominant `hi` term)
    let lo_rest = lo + r2 * a[0] + r * r2 * (a[1] + r * a[2] + r2 * (a[3] + r * a[4]));
    (hi, lo_rest)
}

// ============================================================================
// expm1 — our own, built on exp_portable's argument reduction + polynomial. For non-tiny x we reproduce exp's decomposition
//   exp(x) = scale * (1 + tmp),   scale = 2^(k/N),   tmp = tail + poly(r)
// and reconstruct expm1(x) = (scale - 1) + scale*tmp with a compensated
// subtraction so the leading digits are not lost. For small |x| (k == 0) we
// evaluate the exp polynomial directly (expm1 ~ r + poly), and for tiny |x| we
// return x (expm1(x) -> x with no representable correction).
// ============================================================================

/// e^x - 1 — faithful (~0.5 ULP) deterministic double-precision expm1.
pub(crate) fn excel_expm1(x: f64) -> f64 {
    let ix = asuint64(x);
    let abstop = top12(x) & 0x7ff;

    // |x| < 0x1p-53: expm1(x) == x to nearest (including +-0 and subnormals),
    // because the next term x^2/2 is below 0.5 ULP of x.
    if abstop < top12(f64::from_bits(0x3ca0000000000000)) {
        // 0x1p-53
        return x;
    }

    // Special / out-of-range handling.
    // top12(0x1p6)=... use |x| >= 0x1.63108c75a1937p+9 ~ 708 overflow; and
    // x <= -0x1.2b708872320e2p+5 (~ -37.4) => expm1 == -1 to nearest.
    if abstop >= top12(708.0_f64) {
        // near the exp overflow / large-magnitude regime, or inf/nan
        if abstop >= 0x7ff {
            // inf or nan
            if ix == asuint64(f64::NEG_INFINITY) {
                return -1.0;
            }
            // +inf -> +inf ; nan -> nan (x propagates, +1 keeps nan)
            return x + x;
        }
        if x > 0.0 {
            // exp overflows -> expm1 overflows to +inf
            return f64::INFINITY;
        }
        // very negative: expm1(x) == -1 (exp(x) underflows below 0.5 ULP of 1)
        return -1.0;
    }
    // For x <= about -37 (still finite, abstop below 708 top12 only if |x|<512),
    // handle the "expm1 == -1" saturation explicitly: exp(x) < 2^-54 => e^x-1
    // rounds to -1.
    if x < -37.0 {
        return -1.0;
    }

    // ---- exp's argument reduction (no-FMA path, matches excel_exp) ----
    let z = EXP_INVLN2N * x;
    let kd0 = z + EXP_SHIFT;
    let ki = asuint64(kd0);
    let kd = kd0 - EXP_SHIFT;
    let r = x + kd * EXP_NEGLN2HIN + kd * EXP_NEGLN2LON;
    let idx = (2 * (ki % N_EXP)) as usize;
    let top = ki << (52 - EXP_TABLE_BITS);
    let tail = asdouble(EXP_TAB[idx]);
    let sbits = EXP_TAB[idx + 1].wrapping_add(top);
    let r2 = r * r;
    // tmp such that exp(x) = scale * (1 + tmp)
    let tmp = tail + r + r2 * (c2() + r * c3()) + r2 * r2 * (c4() + r * c5());
    let scale = asdouble(sbits);

    // expm1(x) = scale*(1+tmp) - 1 = (scale - 1) + scale*tmp
    // Compute (scale - 1) with a compensated split so we keep the low bits when
    // scale is close to 1 (small k). Use a two-sum of (scale - 1).
    let sm1 = scale - 1.0;
    // exact error of (scale - 1): scale - 1 is exact when |k| small... not
    // always. Recover the rounding remainder of scale-1 via Dekker two-sum with
    // the known operands (scale, -1.0).
    // two_sum(scale, -1.0): s = scale + (-1); bb = s - scale; err = (scale-(s-bb)) + (-1 - bb)
    let s = sm1;
    let bb = s - scale;
    let err = (scale - (s - bb)) + (-1.0 - bb);
    // result = s + (scale*tmp + err), added in increasing-magnitude order.
    let y = scale * tmp + err;
    s + y
}

// ============================================================================
// log1p — built on excel_log's poly1 double-double kernel (for small |x|) and
// the main log table path (for the rest); our own composition.
// For the rest we form 1+x as a compensated (hi, lo) pair so no precision is
// lost, take log(hi) via the main kernel, and add the exact correction lo/hi.
// ============================================================================

/// log(1 + x) — faithful (~0.5 ULP) deterministic double-precision log1p.
pub(crate) fn excel_log1p(x: f64) -> f64 {
    let ix = asuint64(x);
    let top = top16(x);

    // ---- edge cases ----
    // log1p(0) = +0 ; log1p(-0) = -0 (preserve sign of zero).
    if x == 0.0 {
        return x;
    }
    if x.is_nan() {
        return x + x;
    }
    if x == f64::INFINITY {
        return f64::INFINITY;
    }
    // x < -1 -> NaN ; x == -1 -> -inf.
    if x < -1.0 {
        return (x - x) / (x - x); // NaN
    }
    if x == -1.0 {
        return f64::NEG_INFINITY;
    }

    // ---- small |x|: direct poly1 double-double kernel with f = x ----
    // The __log close-to-1 branch computes log(1+r) with r = (input) - 1. Here
    // the input IS 1+x, so r = x exactly (no rounding), giving a cancellation-
    // free log1p for |x| in [-0x1p-4, 0x1.09p-4].
    // Bounds mirror excel_log's close-to-1 window, expressed on x directly.
    let x_lo = -f64::from_bits(0x3fb0000000000000); // -0x1p-4
    let x_hi = f64::from_bits(0x3fb0900000000000); //  0x1.09p-4
    if x >= x_lo && x <= x_hi {
        let r = x;
        let r2 = r * r;
        let r3 = r * r2;
        let b = &LOG_POLY1;
        let mut y = r3
            * (b[1]
                + r * b[2]
                + r2 * b[3]
                + r3 * (b[4]
                    + r * b[5]
                    + r2 * b[6]
                    + r3 * (b[7] + r * b[8] + r2 * b[9] + r3 * b[10])));
        let w = r * f64::from_bits(0x41a0000000000000); // 0x1p27
        let rhi = r + w - w;
        let rlo = r - rhi;
        let w2 = rhi * rhi * b[0]; // b[0] == -0.5
        let hi = r + w2;
        let mut lo = r - hi + w2;
        lo += b[0] * rlo * (rhi + r);
        y += lo;
        y += hi;
        return y;
    }

    // ---- general path: form 1+x as compensated (uhi, ulo), then
    //      log1p(x) = log(uhi) + ulo/uhi. ----
    let _ = (ix, top);
    // two_sum(1.0, x) (Knuth, no ordering assumption) so uhi + ulo == 1 + x
    // EXACTLY. ulo captures the bits of x lost when rounding 1+x.
    let uhi = 1.0 + x;
    let bv = uhi - 1.0;
    let ulo = (1.0 - (uhi - bv)) + (x - bv);

    // uhi is in (0, 2) and normal here (|x| may be up to 1e6). If uhi happens to
    // land in the close-to-1 window we still get a correct result via the table
    // kernel below (poly1 already handled small x). Get log(uhi) as (hi, lo_rest)
    // and inject the correction ulo/uhi BEFORE the single final rounding:
    //   log(1+x) = log(uhi + ulo) = log(uhi) + ulo/uhi  (d log/du = 1/u).
    let (hi, mut lo_rest) = log_general_hi_lo(asuint64(uhi));
    lo_rest += ulo / uhi;
    hi + lo_rest
}

/// sqrt(x) — IEEE-754 correctly-rounded, deterministic (hardware SQRTSD).
#[inline]
pub(crate) fn excel_sqrt(x: f64) -> f64 {
    x.sqrt()
}

/// Public worksheet SQRT candidate: extended square root followed by a
/// binary64 store. W111 discovery distinguishes this from a single binary64
/// rounding at 153 of 5,676 fresh normal/zero inputs. Other callers keep their
/// separately evidenced `excel_sqrt` graph until tested.
#[inline]
pub(crate) fn excel_sqrt_staged(x: f64) -> f64 {
    Native::store(&Native::sqrt(&load(x), CW), CW)
}

/// Shared by this module's tests.
#[cfg(test)]
mod test_support {
    /// A xorshift generator for the random comparisons.
    pub(super) struct Rng(pub(super) u64);
    impl Rng {
        pub(super) fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }
        /// A binary64 with a random significand and sign and a leading exponent in
        /// `lo .. lo + span`.
        pub(super) fn signed(&mut self, lo: i64, span: u64) -> f64 {
            let x = self.positive(lo, span);
            if self.next() & 1 == 0 { x } else { -x }
        }
        pub(super) fn positive(&mut self, lo: i64, span: u64) -> f64 {
            let e = (1023 + lo + (self.next() % span) as i64) as u64;
            f64::from_bits((self.next() & 0x000f_ffff_ffff_ffff) | (e << 52))
        }
    }
}

/// The LN witnesses of `x87_excel_ground_truth.tsv` where the software x87 gives the other
/// neighbour (dc-8dg): the hardware's `FYL2X` and the exactly rounded `FYL2X` differ by one
/// unit of the 64-bit significand, and that unit decides the binary64 rounding. These rows
/// were harvested as the hardest near-midpoint LN inputs; on random inputs the LN chains
/// differ 3 times in 200,000.
/// The EXP witnesses where the chain ([`x87_chains`], dc-96l.3) gives the binary64 neighbour of
/// Excel's result. Four rows were listed until 2026-12-04 (0x3fe4a631cec5f8da, 0x3ff1f4e8c801c7ce,
/// 0x400381fcca4a56ce, 0xbff5a2abdfff61bf): the chain took the reciprocal for every negative
/// argument, Excel takes it for every negative fraction after `FRNDINT` (ww34, dc-0x8zi); with
/// that rule all 136 rows match, as do 12,063 fresh EXP answers. The three leaves of dc-ymjf.2.31
/// (the POISSON.DIST oc33238 exponential and the GAMMA oc4360 and reflection exponentials), which
/// the earlier chain missed by one unit, were added on 2026-12-08: 139 rows.
#[cfg(test)]
const EXP_WITNESSES_THE_CLEAN_ROOM_CHAIN_ROUNDS_THE_OTHER_WAY: [u64; 0] = [];

#[cfg(test)]
const LN_WITNESSES_EXACT_FYL2X_ROUNDS_THE_OTHER_WAY: [u64; 18] = [
    0x0d45fbbe4b0e7d55,
    0x0dbe4e3a44304ad6,
    0x11f544676cf1bf2f,
    0x1eb393c13e56f40a,
    0x23a4108745e19fab,
    0x2d152de2df4ff1e8,
    0x2d20badbb5556728,
    0x2d3693905c941f14,
    0x2e68258fb8991289,
    0x420be30a078fed72,
    0x4574658f6970c8b6,
    0x461d6906690fdadb,
    0x4d7d2f67e7585ef8,
    0x4fb4742155e8cc52,
    0x501baf60a3904e63,
    0x559d2eada7837182,
    0x603a2ee36db86f49,
    0x6fffb3b90594a629,
];

#[cfg(test)]
#[path = "../../../tests/f1_support/x87_cpu.rs"]
pub(crate) mod x87_cpu;

#[cfg(test)]
mod tests {
    use super::*;
    use test_support::Rng;

    /// Worksheet ATAN observed through Touchstone on AMD (dc-gj1cr.6).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn amd_atan_matches_touchstone_for_reduced_angles() {
        for (input, expected) in [
            (0x3fa4_57ed_c0e0_2768, 0x3fa4_5530_cf69_397c),
            (0x3fc4_244c_1b9f_fc88, 0x3fc3_fa5c_07a2_12e2),
            (0x3fd5_a931_0269_b5e1, 0x3fd4_e2ea_c9c9_055d),
            (0x3fe6_7223_f1ee_6c2c, 0x3fe3_92f0_f6d2_f5c6),
            (0x3ff8_b6cc_59e7_9c26, 0x3fef_e142_ad32_27b9),
            // Excel 16.0.20625.20206 on Ryzen 7 4800H. The former fits
            // missed the rounding boundary below 1/2, above 1/2 and above 1.
            (0x3fda_d83f_26db_b4cb, 0x3fd9_6b0e_8584_27a1),
            (0xbfe6_22b5_9ad4_86c6, 0xbfe3_5d75_e93e_101e),
            (0x3ff3_d4c6_6f80_e4f5, 0x3fec_8a93_2a11_0af6),
        ] {
            assert_eq!(
                atan_reduced_with::<SoftAmd>(f64::from_bits(input)).to_bits(),
                expected,
                "ATAN input {input:016x}"
            );
        }
    }

    /// Worksheet TAN observed through Touchstone on AMD (dc-gj1cr.7).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn amd_tan_matches_touchstone_for_small_remainders() {
        for (input, expected) in [
            (0x3eb9_15b4_170d_e137, 0x3eb9_15b4_170d_f5c5),
            (0x3f7b_8ff0_4024_ede1, 0x3f7b_900b_83c0_be0d),
            (0x4095_2216_56f7_b19e, 0xc02e_2d52_d02e_38bf),
            (0x3fc4_67ab_bc64_f8a7, 0x3fc4_945f_e615_0d07),
            (0x3fd8_9b34_ddbd_7f8b, 0x3fd9_e51b_cf65_99b1),
            (0x402f_d2c5_becf_93c7, 0x3fca_70c7_2d96_068a),
            (0x4010_de30_9d72_b450, 0x3ffd_9c3a_48d0_9eaa),
            (0x3fe4_209b_0225_8d5d, 0x3fe7_481f_1da3_4df5),
            // Touchstone on Ryzen 7 4800H, Excel 16.0.20625.20206. The old ratio
            // missed a direct result on each side of 1/2 and an odd quadrant.
            (0x3fd0_5450_d3df_b9c8, 0x3fd0_b174_3ebe_758c),
            (0x3fe6_d699_24bf_76c8, 0x3feb_b613_0562_6d79),
            (0x3feb_2cb4_b736_0bf3, 0x3ff2_2f29_b763_21cb),
        ] {
            assert_eq!(
                tan_with::<SoftAmd>(f64::from_bits(input)).to_bits(),
                expected,
                "TAN input {input:016x}"
            );
        }
    }

    /// dc-6qki, dc-8dg: the software x87's double-rounded operations equal the x87 hardware's,
    /// operation for operation, over random operands of mixed magnitudes, among which a few
    /// hundred per operation are the near-midpoint cases where the double rounding moves the
    /// result; and over operands at the ends of the binary64 range.
    #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
    /// Native-only: it runs the x87 hardware, which only x86_64 has.
    #[test]
    fn software_x87_arithmetic_matches_the_x87_hardware() {
        let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
        let mut moved = [0usize; 5];
        for i in 0..400_000 {
            let (a, b) = if i % 8 == 7 {
                // Products and quotients that leave the normal range, and huge operands.
                (rng.signed(-1022, 2046), rng.signed(-1022, 2046))
            } else {
                (rng.positive(-20, 40), rng.signed(-20, 40))
            };
            let cases = [
                (x87::add(a, b), binary_with::<Soft>(Soft::add, a, b), a + b),
                (x87::sub(a, b), binary_with::<Soft>(Soft::sub, a, b), a - b),
                (x87::mul(a, b), binary_with::<Soft>(Soft::mul, a, b), a * b),
                (x87::div(a, b), binary_with::<Soft>(Soft::div, a, b), a / b),
                (
                    x87::recip(b),
                    binary_with::<Soft>(Soft::div, 1.0, b),
                    1.0 / b,
                ),
            ];
            for (op, (hardware, software, single)) in cases.into_iter().enumerate() {
                assert_eq!(
                    hardware.to_bits(),
                    software.to_bits(),
                    "op {op} a={a:e} b={b:e}"
                );
                if hardware.to_bits() != single.to_bits() {
                    moved[op] += 1;
                }
            }
        }
        assert!(
            moved.iter().all(|&n| n > 20),
            "too few near-midpoint cases: {moved:?}"
        );
    }

    /// dc-8dg: the ATAN chains over [`Fpu`] on the hardware backend give the bits of the x87
    /// assembly they stand beside.
    #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
    /// Native-only: it runs the x87 hardware, which only x86_64 has.
    #[test]
    fn chains_on_the_hardware_backend_equal_the_x87_assembly() {
        let mut rng = Rng(0x2545_f491_4f6c_dd1d);
        for _ in 0..20_000 {
            let x = rng.signed(-30, 40);
            assert_eq!(
                atan_with::<Hard>(x).to_bits(),
                x87::atan(x).to_bits(),
                "atan {x:e}"
            );
            assert_eq!(
                atan_reduced_with::<Hard>(x).to_bits(),
                x87::atan_reduced(x).to_bits(),
                "atan_reduced {x:e}"
            );
        }
    }

    /// dc-8dg: how often the software x87 and the hardware give different binary64 results, chain
    /// by chain, over random arguments (`SOFT87_N` per chain, 100,000 by default). Run with
    /// `cargo test -p calc-func --release --lib software_chains -- --ignored --nocapture`.
    #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
    /// Native-only: it runs the x87 hardware, which only x86_64 has.
    #[test]
    #[ignore]
    fn software_chains_against_the_hardware() {
        let n: usize = std::env::var("SOFT87_N")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(100_000);
        let run = |name: &str, seed: u64, f: &dyn Fn(&mut Rng) -> (f64, f64, String)| {
            let mut rng = Rng(seed);
            let mut differ = 0usize;
            for _ in 0..n {
                let (hardware, software, what) = f(&mut rng);
                if hardware.to_bits() != software.to_bits()
                    && !(hardware.is_nan() && software.is_nan())
                {
                    if differ < 3 {
                        eprintln!(
                            "  {name} {what}: hardware {:016x} software {:016x}",
                            hardware.to_bits(),
                            software.to_bits()
                        );
                    }
                    differ += 1;
                }
            }
            eprintln!("{name}: {differ} of {n} differ");
        };
        run("ATAN", 6, &|r| {
            let x = r.signed(-30, 60);
            (excel_atan(x), atan_with::<Soft>(x), format!("{x:e}"))
        });
        run("ATAN reduced", 7, &|r| {
            let x = r.signed(-30, 60);
            (
                excel_atan_reduced(x),
                atan_reduced_with::<Soft>(x),
                format!("{x:e}"),
            )
        });
        run("SIN", 8, &|r| {
            let x = r.signed(-20, 47);
            (excel_sin(x), sin_with::<Soft>(x), format!("{x:e}"))
        });
        run("COS", 9, &|r| {
            let x = r.signed(-20, 47);
            (excel_cos(x), cos_with::<Soft>(x), format!("{x:e}"))
        });
        run("TAN", 10, &|r| {
            let x = r.signed(-20, 47);
            (excel_tan(x), tan_with::<Soft>(x), format!("{x:e}"))
        });
        run("SQRT staged", 14, &|r| {
            let x = r.positive(-1022, 2046);
            (
                excel_sqrt_staged(x),
                Soft::store(&Soft::sqrt(&load(x), CW), CW),
                format!("{x:e}"),
            )
        });
    }

    /// Excel's EXP and LN through the interface the rest of the crate calls
    /// ([`excel_exp`], [`excel_log`]) against every witness harvested from live Excel
    /// (`x87_excel_ground_truth.tsv`). Every EXP row matches except
    /// [`EXP_WITNESSES_THE_CLEAN_ROOM_CHAIN_ROUNDS_THE_OTHER_WAY`], each one unit of the last place
    /// away, on both backends. Hardware LN results are exact against the measured CPU vendor
    /// in `x87_cpu` for its listed rows, and against the original reading for every other row.
    /// The AMD model matches the original Excel LN readings. The Intel model matches Intel's
    /// measured x87 answers. The exact-rounding reference independently retains its measured
    /// differences in [`LN_WITNESSES_EXACT_FYL2X_ROUNDS_THE_OTHER_WAY`].
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn exp_and_ln_against_live_excel() {
        const GROUND_TRUTH: &str = include_str!("x87_excel_ground_truth.tsv");
        let software = backend_name() != "hard";
        // The Intel model answers LN as the Intel hardware does on every witness here.
        let intel_model = backend_name().ends_with("-intel");
        let (mut exp_rows, mut ln_rows, mut ln_differ) = (0u32, 0u32, Vec::new());
        let mut exp_differ = Vec::new();
        for line in GROUND_TRUTH
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
        {
            let mut it = line.split('\t');
            let func = it.next().unwrap();
            let x = f64::from_bits(u64::from_str_radix(it.next().unwrap(), 16).unwrap());
            let want = u64::from_str_radix(it.next().unwrap(), 16).unwrap();
            match func {
                "EXP" => {
                    exp_rows += 1;
                    let got = excel_exp(x).to_bits();
                    if got != want {
                        assert_eq!(got.abs_diff(want), 1, "EXP x={:016x}", x.to_bits());
                        exp_differ.push(x.to_bits());
                    }
                }
                "LN" => {
                    ln_rows += 1;
                    let got = excel_log(x).to_bits();
                    let want = if let Some(row) = x87_cpu::find("LN", x.to_bits()) {
                        assert_eq!(
                            want,
                            row.for_vendor(x87_cpu::AMD_RYZEN_7_4800H.vendor).bits,
                            "original Excel reading"
                        );
                        if software {
                            assert_eq!(
                                got,
                                row.expected_bits(),
                                "software LN x={:016x}",
                                x.to_bits()
                            );
                            want // Preserve the software backend's own difference list below.
                        } else {
                            row.expected_bits()
                        }
                    } else {
                        want
                    };
                    if got != want {
                        assert!(
                            software,
                            "LN x={:016x}: got {got:016x} want {want:016x}",
                            x.to_bits()
                        );
                        assert_eq!(got.abs_diff(want), 1, "LN x={:016x}", x.to_bits());
                        ln_differ.push(x.to_bits());
                    }
                }
                _ => {}
            }
        }
        assert_eq!((exp_rows, ln_rows), (139, 113));
        assert_eq!(
            exp_differ,
            EXP_WITNESSES_THE_CLEAN_ROOM_CHAIN_ROUNDS_THE_OTHER_WAY
        );
        if intel_model {
            // Of the 113 witnesses the Intel model differs from Excel on the AMD machine on
            // exactly the 13 inputs where the Intel hardware does.
            let mut vendor_rows: Vec<u64> = x87_cpu::ROWS
                .iter()
                .filter(|row| row.function == "LN")
                .map(|row| row.input)
                .collect();
            vendor_rows.sort_unstable();
            ln_differ.sort_unstable();
            assert_eq!(ln_differ, vendor_rows);
        } else {
            assert!(ln_differ.is_empty(), "AMD LN differences: {ln_differ:x?}");
        }
        #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
        for bits in LN_WITNESSES_EXACT_FYL2X_ROUNDS_THE_OTHER_WAY {
            if !keeps_64_bits() {
                break;
            }
            let x = load(f64::from_bits(bits));
            let hard = Hard::fyl2x(&ext_ln2(), &x, CW);
            let soft = Soft::fyl2x(&ext_ln2(), &x, CW);
            if let Some(row) = x87_cpu::find("LN", bits) {
                let expected = row.hardware_bits();
                assert_eq!(
                    Hard::store(&hard, CW).to_bits(),
                    expected,
                    "hardware FYL2X {bits:016x}"
                );
                assert_eq!(
                    Soft::store(&soft, CW).to_bits(),
                    row.software_bits,
                    "software FYL2X {bits:016x}"
                );
            } else {
                assert_ne!(hard, soft, "{bits:016x}");
            }
        }
    }

    /// `x87_cpu` reads its pins for the vendor the chosen backend answers as: the processor's on
    /// Hard, the model's on Hybrid and Soft (dc-gj1cr.11). On every listed row the entry point
    /// gives the bits `x87_cpu` expects for this build.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn x87_cpu_expects_what_the_chosen_backend_answers() {
        let name = backend_name();
        let vendor: [u8; 12] = if name == "hard" {
            #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
            {
                let leaf = core::arch::x86_64::__cpuid(0);
                let mut vendor = [0; 12];
                for (k, reg) in [leaf.ebx, leaf.edx, leaf.ecx].into_iter().enumerate() {
                    vendor[4 * k..4 * k + 4].copy_from_slice(&reg.to_le_bytes());
                }
                vendor
            }
            #[cfg(not(any(target_arch = "x86", target_arch = "x86_64")))]
            unreachable!("Hard exists on x86_64 only")
        } else if name.ends_with("-intel") {
            *b"GenuineIntel"
        } else {
            *b"AuthenticAMD"
        };
        assert_eq!(x87_cpu::answering_vendor(), vendor, "on {name}");
        assert_eq!(
            x87_cpu::answers_as_intel(),
            vendor == *b"GenuineIntel",
            "answers as Intel on {name}"
        );
        assert_eq!(
            x87_cpu::AMD_RYZEN_7_4800H.compares_on_active_backend(),
            vendor == *b"AuthenticAMD",
            "compares with the AMD pins on {name}"
        );
        for row in x87_cpu::ROWS {
            let x = f64::from_bits(row.input);
            let got = match row.function {
                "LN" => excel_log(x),
                "COS" => excel_cos(x),
                other => panic!("x87_cpu row of {other}"),
            };
            assert_eq!(
                got.to_bits(),
                row.expected_bits(),
                "{}({:#018x}) on {name}",
                row.function,
                row.input
            );
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn spot_values() {
        assert_eq!(excel_exp(0.0).to_bits(), 1.0f64.to_bits());
        assert_eq!(excel_exp(1.0).to_bits(), std::f64::consts::E.to_bits());
        assert_eq!(excel_log(1.0).to_bits(), 0.0f64.to_bits());
        assert_eq!(excel_log(std::f64::consts::E), 1.0);
        assert_eq!(excel_log10(1000.0), 3.0);
    }

    // Golden (x_bits, cr_bits) pulled from the W108-A corpus. These pin the
    // *portable* faithful core (`exp_portable`/`log_portable` and the
    // expm1/log1p/sqrt kernels) to the correctly-rounded value. Excel parity of
    // EXP/LN is covered by `exp_and_ln_against_live_excel`.
    const GOLDEN: &[(&str, u64, u64)] = &[
        ("EXP", 0xc034000000000000, 0x3e21b48655f37267),
        ("EXP", 0xc034000000000010, 0x3e21b48655f3714c),
        ("EXP", 0xc033ffffffffffef, 0x3e21b48655f37394),
        ("EXP", 0xc034000000000029, 0x3e21b48655f36f91),
        ("LN", 0x3fe0000000000000, 0xbfe62e42fefa39ef),
        ("LN", 0x3fe000000000000e, 0xbfe62e42fefa39d3),
        ("LN", 0x3fe0000000000015, 0xbfe62e42fefa39c5),
        ("LN", 0x3fe02f71aaff02f7, 0xbfe5cfeb44399090),
        ("SQRT", 0x3eb0c6f7a0b5ed8d, 0x3f50624dd2f1a9fc),
        ("SQRT", 0x3eb0c6f7a0b5ed98, 0x3f50624dd2f1aa01),
        ("SQRT", 0x3eb0c6f7a0b5edad, 0x3f50624dd2f1aa0b),
        ("SQRT", 0x3eb0c6f7a0b5eda4, 0x3f50624dd2f1aa07),
        // expm1/log1p CR goldens (mpmath prec 240)
        ("EXPM1", 0x3fda53e707e19ead, 0x3fe048c94c677b63),
        ("EXPM1", 0x3fdb3061c79b5d80, 0x3fe0f03fea9c350d),
        ("EXPM1", 0x3fdc0cdc87551c53, 0x3fe199fb57f320f9),
        ("EXPM1", 0x3fdce957470edb26, 0x3fe2460372d441c9),
        ("LOG1P", 0xbf7e4c6824a105fb, 0xbf7e693c89601f4e),
        ("LOG1P", 0x3f7ab037b0fcada5, 0x3f7a9a0e2db5905f),
        ("LOG1P", 0xbf946ef81ba4d29a, 0xbf94a3dd68efff1c),
        ("LOG1P", 0xbf9462c5719f45e5, 0xbf94976b3dc504e8),
    ];

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn golden_matches_cr() {
        for &(f, xb, crb) in GOLDEN {
            let x = f64::from_bits(xb);
            let got = match f {
                "EXP" => exp_portable(x),
                "LN" => log_portable(x),
                "SQRT" => excel_sqrt(x),
                "EXPM1" => excel_expm1(x),
                "LOG1P" => excel_log1p(x),
                _ => unreachable!(),
            }
            .to_bits();
            assert_eq!(
                got, crb,
                "{} x=0x{:016x}: got 0x{:016x} want 0x{:016x}",
                f, xb, got, crb
            );
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn expm1_edge_cases() {
        assert_eq!(excel_expm1(0.0).to_bits(), 0.0f64.to_bits()); // +0
        assert_eq!(excel_expm1(-0.0).to_bits(), (-0.0f64).to_bits()); // -0 preserved
        assert_eq!(excel_expm1(f64::NEG_INFINITY), -1.0);
        assert_eq!(excel_expm1(f64::INFINITY), f64::INFINITY);
        assert!(excel_expm1(f64::NAN).is_nan());
        assert_eq!(excel_expm1(1000.0), f64::INFINITY); // overflow
        assert_eq!(excel_expm1(-1000.0), -1.0); // saturates to -1
        assert_eq!(excel_expm1(-50.0), -1.0); // exp(-50) below 0.5 ULP of 1
        // tiny x: expm1(x) == x
        let tiny = f64::from_bits(0x3c80000000000000); // 0x1p-55
        assert_eq!(excel_expm1(tiny).to_bits(), tiny.to_bits());
        // expm1(1): the correctly-rounded double is 0x3ffb7e151628aed3 (mpmath).
        // Note this is NOT (E - 1.0) = 0x3ffb7e151628aed2, which is 1 ULP low —
        // exactly the cancellation expm1 exists to avoid.
        assert_eq!(excel_expm1(1.0).to_bits(), 0x3ffb7e151628aed3);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn log1p_edge_cases() {
        assert_eq!(excel_log1p(0.0).to_bits(), 0.0f64.to_bits()); // +0
        assert_eq!(excel_log1p(-0.0).to_bits(), (-0.0f64).to_bits()); // -0 preserved
        assert_eq!(excel_log1p(-1.0), f64::NEG_INFINITY);
        assert!(excel_log1p(-1.5).is_nan()); // x < -1
        assert!(excel_log1p(-2.0).is_nan());
        assert_eq!(excel_log1p(f64::INFINITY), f64::INFINITY);
        assert!(excel_log1p(f64::NAN).is_nan());
        // consistency with log: log1p(x) == log(1+x) where 1+x is exact
        assert_eq!(excel_log1p(1.0).to_bits(), excel_log(2.0).to_bits());
        assert_eq!(excel_log1p(7.0).to_bits(), excel_log(8.0).to_bits());
    }

    /// The trig pins on one backend; returns the rows that differ.
    fn trig_pin_mismatches<F: Fpu>() -> Vec<String> {
        let mut bad = Vec::new();
        let mut check = |name: &str, got: f64, want: u64| {
            if got.to_bits() != want {
                bad.push(format!(
                    "{name}: got {:016x} want {want:016x}",
                    got.to_bits()
                ));
            }
        };
        let cos = |x: f64| {
            if x.abs() < f64::from_bits(0x3E50000000000000) {
                1.0
            } else {
                cos_with::<F>(x)
            }
        };
        let sin_rows: &[(u64, u64)] = &[
            (0x419ffffffc000000, 0xbfee977f5248babf), // SIN(134217727), old 5664-ULP row
            (0x40f86a0000000000, 0x3fa24daa9c527f7c), // SIN(100000)
            (0xc0f86a0000000000, 0xbfa24daa9c527f7c), // SIN(-100000)
        ];
        for &(xb, want) in sin_rows {
            check(
                &format!("SIN {xb:016x}"),
                sin_with::<F>(f64::from_bits(xb)),
                want,
            );
        }
        let cos_rows: &[(u64, u64)] = &[
            (0x40489b7812ada40a, 0x3fdfcbaf84b75409), // COS(49.214601836), old 1-ULP row
            // G4-07 odd-quadrant tangent-square publication discriminators and
            // their immediate neighbors. The former FSIN branch missed the two
            // interior even-bit phases by one ULP.
            (0x4062a6de04ab68ff, 0xbf86a0d99f46d96c),
            (0x4062a6de04ab6900, 0xbf86a0d99f46996e),
            (0x4062a6de04ab6901, 0xbf86a0d99f46596e),
            (0x4062a6de04ab6902, 0xbf86a0d99f461970),
            (0x4062a6de04ab6903, 0xbf86a0d99f45d970),
        ];
        for &(xb, want) in cos_rows {
            check(&format!("COS {xb:016x}"), cos(f64::from_bits(xb)), want);
        }
        // COS small-argument shortcut: strictly below 2^-26 -> exactly 1.0;
        // 2^-26 itself takes the FPTAN chain (1 - ulp).
        let t = f64::from_bits(0x3E50000000000000);
        check(
            "COS below 2^-26",
            cos(f64::from_bits(t.to_bits() - 1)),
            1.0f64.to_bits(),
        );
        check(
            "COS above -2^-26",
            cos(-f64::from_bits(t.to_bits() - 1)),
            1.0f64.to_bits(),
        );
        check("COS 2^-26", cos(t), 0x3fefffffffffffff);
        let tan_rows: &[(u64, u64)] = &[
            (0x4128574328f5c28f, 0x4023ebd3414768f1), // TAN(797601.58), old 719-ULP row
            (0x40f86a0000000000, 0xbfa250a9d5033223), // TAN(100000)
        ];
        for &(xb, want) in tan_rows {
            check(
                &format!("TAN {xb:016x}"),
                tan_with::<F>(f64::from_bits(xb)),
                want,
            );
        }
        // Reciprocal family at 100000 (old 351-ULP rows): double-rounded recip
        // of the published primaries.
        let x = f64::from_bits(0x40f86a0000000000);
        let recip = |v: f64| binary_with::<F>(F::div, 1.0, v);
        check("COT", recip(tan_with::<F>(x)), 0xc03bf480ac5b2f41);
        check("CSC", recip(sin_with::<F>(x)), 0x403bf91476e180a3);
        check("SEC", recip(cos(x)), 0xbff0029eabb0db59);
        bad
    }

    /// W109 G4-01/G4-07 trig identification pins from Excel 16.0 build 20131 on an AMD
    /// Ryzen 7 4800H, Windows x64. The same fixture includes the bit-resolution COS controls.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn trig_matches_live_excel_pinned_witnesses() {
        let software = trig_pin_mismatches::<Soft>();
        assert!(software.is_empty(), "software x87: {software:?}");
        if !x87_cpu::AMD_RYZEN_7_4800H.compares_on_active_backend() {
            return;
        }
        let active = trig_pin_mismatches::<Native>();
        assert!(active.is_empty(), "active x87 backend: {active:?}");
        // The entry points add the non-finite and small-COS guards to the same chains.
        assert_eq!(
            excel_sin(f64::from_bits(0x40f86a0000000000)).to_bits(),
            0x3fa24daa9c527f7c
        );
        assert_eq!(
            excel_cos(f64::from_bits(0x3E50000000000000)).to_bits(),
            0x3fefffffffffffff
        );
        assert_eq!(
            excel_tan(f64::from_bits(0x40f86a0000000000)).to_bits(),
            0xbfa250a9d5033223
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn edge_cases() {
        assert_eq!(excel_exp(0.0).to_bits(), 1.0f64.to_bits());
        assert_eq!(excel_exp(-0.0).to_bits(), 1.0f64.to_bits());
        assert_eq!(excel_log(1.0).to_bits(), 0.0f64.to_bits()); // +0.0, not -0.0
        assert!(excel_log(-1.0).is_nan());
        assert_eq!(excel_log(f64::INFINITY), f64::INFINITY);
        assert_eq!(excel_log(0.0), f64::NEG_INFINITY);
        assert_eq!(excel_exp(f64::NEG_INFINITY), 0.0);
        assert_eq!(excel_exp(710.0), f64::INFINITY); // overflow
        assert_eq!(excel_exp(-746.0), 0.0); // underflow to 0
        assert!(excel_exp(f64::NAN).is_nan());
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn beta_basym_soft_matches_native() {
        let eps = 2.220_446_049_250_313e-16;
        let samples: &[(f64, f64, f64)] = &[
            (392_649.5, 950_577.5, 2_774.265_028_519_062),
            (392_649.5, 950_577.5, 0.0),
            (392_649.5, 950_577.5, 4.101_007_882_277_966e-8),
            (5.0e9, 5.0e9, 0.0),
            (5.0e9, 4_999_999_999.5, 0.25),
        ];
        for &(a, b, lam) in samples {
            let soft = x87_chains::beta_basym::<SoftTwin>(a, b, lam, eps).unwrap().to_bits();
            let native = x87_chains::beta_basym::<Native>(a, b, lam, eps).unwrap().to_bits();
            assert_eq!(
                soft, native,
                "a={a} b={b} lam={lam}: soft={soft:#018x} native={native:#018x}"
            );
        }
    }

    /// dc-j9k.567 (review nr3): once `t*u*summ` falls below DBL_MIN the result must stay 0 as
    /// lambda grows; a stored product that rounds to 0.0 used to fall through to 2^-1074.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn beta_basym_underflow_is_monotone() {
        let eps = 2.220_446_049_250_313e-16;
        for lam in [
            2.72110981788201e6,
            2.7211100831613326e6,
            2.7211111442786246e6,
        ] {
            let v = x87_chains::beta_basym::<Native>(1.0e10, 1.0e10, lam, eps).unwrap();
            assert_eq!(v.to_bits(), 0, "lam={lam}: {:#x}", v.to_bits());
        }
    }
}
