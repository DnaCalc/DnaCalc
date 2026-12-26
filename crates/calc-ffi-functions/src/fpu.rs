//! The floating-point state of the program that calls. Some programs (Delphi's, or C with `_controlfp`) let a division by
//! zero or a lost bit stop them, or flush the smallest numbers to zero; the engine calculates in the state every other
//! program has, and puts the caller's back.

/// The caller's state, put back when this is dropped.
pub(crate) struct HostState {
    #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
    x87: [u32; 7],
    #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
    sse: u32,
}

#[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
impl HostState {
    pub(crate) fn take() -> Self {
        let mut held = HostState { x87: [0; 7], sse: 0 };
        // Round to nearest, no exception stops the program, no number is flushed to zero.
        let usual = 0x1F80_u32;
        // SAFETY: both stores write a live local of the size the instruction needs (28 and 4 bytes). `fnstenv` masks the
        // x87 exceptions once it has stored them; `fnclex` clears those that wait.
        unsafe {
            std::arch::asm!(
                "fnstenv [{x87}]", "fnclex", "stmxcsr dword ptr [{sse}]", "ldmxcsr dword ptr [{usual}]",
                x87 = in(reg) &raw mut held.x87, sse = in(reg) &raw mut held.sse, usual = in(reg) &raw const usual,
                options(nostack),
            );
        }
        held
    }
}

#[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
impl Drop for HostState {
    fn drop(&mut self) {
        // SAFETY: both are what `take` stored.
        unsafe {
            std::arch::asm!(
                "fldenv [{x87}]", "ldmxcsr dword ptr [{sse}]",
                x87 = in(reg) &raw const self.x87, sse = in(reg) &raw const self.sse,
                options(nostack, readonly),
            );
        }
    }
}

#[cfg(not(any(target_arch = "x86", target_arch = "x86_64")))]
impl HostState {
    pub(crate) fn take() -> Self {
        HostState {}
    }
}

#[cfg(all(test, target_arch = "x86_64"))]
mod tests {
    use super::HostState;

    /// Native-only: x86 instructions.
    #[test]
    fn a_program_that_stops_at_a_lost_bit_can_call_and_keeps_its_state() {
        fn state() -> (u16, u32) {
            let (mut control, mut sse) = (0_u16, 0_u32);
            unsafe { std::arch::asm!("fnstcw word ptr [{}]", "stmxcsr dword ptr [{}]", in(reg) &raw mut control, in(reg) &raw mut sse) };
            (control, sse & !0x3F)
        }
        let before = HostState::take();
        // Every x87 exception stops the program, and SSE flushes the smallest numbers to zero.
        let (control, sse) = (0x0340_u16, 0x9FC0_u32);
        unsafe { std::arch::asm!("fldcw word ptr [{}]", "ldmxcsr dword ptr [{}]", in(reg) &raw const control, in(reg) &raw const sse) };
        let held = HostState::take();
        let tiny = std::hint::black_box(f64::MIN_POSITIVE) / 8.0;
        let one = std::hint::black_box(1.0_f64);
        let mut lost = 0.0_f64;
        unsafe {
            std::arch::asm!("fld qword ptr [{a}]", "fld1", "fpatan", "fstp qword ptr [{r}]", "fwait", a = in(reg) &raw const one, r = in(reg) &raw mut lost);
        }
        drop(held);
        let after = state();
        drop(before);
        assert_eq!(after, (control, sse));
        assert!(tiny > 0.0 && lost == std::f64::consts::FRAC_PI_4);
    }
}
