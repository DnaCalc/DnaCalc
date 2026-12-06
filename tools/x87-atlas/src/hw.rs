//! The x87 instructions themselves: one execution of one instruction on 80-bit operands under a
//! control word, returning the 80-bit result or results and the status word read directly after
//! the instruction. Operand `a` is loaded first and is ST(1) when the instruction runs; `b` is
//! loaded second and is ST(0). All exceptions stay masked (the low six control-word bits are
//! forced on), so nothing here can trap.

use crate::soft87::Ext80;
use core::arch::asm;

/// What one execution returned: up to two 80-bit values and the status word.
#[derive(Clone, Copy)]
pub struct Out {
    pub r: [Ext80; 2],
    pub n: u8,
    pub sw: u16,
}

const ZERO: Ext80 = Ext80([0u8; 10]);

/// `fninit` first, so the status word starts at zero: the exception flags then hold this
/// instruction's flags only, and a condition code the manuals leave undefined for the instruction
/// reads as the instruction left it from zero, not as an earlier instruction left it (`fnclex`
/// does not clear C0 to C3). `fnstsw` before any store. `fld tbyte` raises no exception (SDM
/// vol. 2, FLD: no #D or #IA for an m80 operand) and sets C1 to zero.
macro_rules! run {
    (load0, $inst:expr, $pops:tt) => { run!(@go [], $inst, $pops) };
    (load1, $inst:expr, $pops:tt) => { run!(@go ["fld tbyte ptr [{b}]"], $inst, $pops) };
    (loada, $inst:expr, $pops:tt) => { run!(@go ["fld tbyte ptr [{a}]"], $inst, $pops) };
    (load2, $inst:expr, $pops:tt) => {
        run!(@go ["fld tbyte ptr [{a}]", "fld tbyte ptr [{b}]"], $inst, $pops)
    };
    (@go [$($load:literal),*], $inst:expr, [$($pop:literal),*]) => {
        |a: &Ext80, b: &Ext80, cw: u16| -> ([Ext80; 2], u16) {
            let cw = cw | 0x003F;
            let mut r0 = ZERO;
            let mut r1 = ZERO;
            let mut save: u16 = 0;
            let mut sw: u16 = 0;
            // SAFETY: the x87 stack is empty on entry (ABI) and every push is popped; all
            // pointers are to live locals; the caller's control word is restored.
            unsafe {
                asm!(
                    "/* {a} {b} {r0} {r1} */",
                    "fnstcw word ptr [{save}]",
                    "fninit",
                    "fldcw word ptr [{cw}]",
                    $($load,)*
                    $inst,
                    "fnstsw ax",
                    "mov word ptr [{sw}], ax",
                    $($pop,)*
                    "fnclex",
                    "fldcw word ptr [{save}]",
                    a = in(reg) a.0.as_ptr(),
                    b = in(reg) b.0.as_ptr(),
                    r0 = in(reg) r0.0.as_mut_ptr(),
                    r1 = in(reg) r1.0.as_mut_ptr(),
                    cw = in(reg) &cw,
                    save = in(reg) &mut save,
                    sw = in(reg) &mut sw,
                    out("ax") _,
                );
            }
            ([r0, r1], sw)
        }
    };
}

/// How an instruction takes operands and leaves results.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Shape {
    /// No operand, one result (the constants).
    Const,
    /// ST(0) in, ST(0) out.
    Unary,
    /// ST(0) in, two out: the first result is ST(1) after the instruction, the second ST(0).
    /// When the instruction pushes nothing (FPTAN and FSINCOS with C2 set), one result: ST(0).
    Unary2,
    /// ST(1), ST(0) in, one result, one pop.
    Binary,
    /// ST(1), ST(0) in, result in ST(0), ST(1) kept (FSCALE, FPREM, FPREM1).
    BinaryKeep,
    /// ST(0) in, flags only (FXAM, FTST).
    Flags1,
    /// ST(1), ST(0) in, flags only (FCOM, FUCOM: ST(0) compared with ST(1)).
    Flags2,
    /// ST(0) in, a memory store out (the bytes are returned zero-extended in an 80-bit image).
    Store,
    /// ST(0) and a memory operand in (the low bytes of `b`'s image: binary32, binary64, int16 or
    /// int32), one result in ST(0).
    BinaryMem,
    /// A memory operand in (the low bytes of `b`'s image), one result pushed.
    Load,
    /// ST(1), ST(0) in, the comparison in EFLAGS: the result image holds ZF, PF and CF (mask 45h).
    Compare,
}

pub struct Inst {
    pub name: &'static str,
    pub shape: Shape,
    pub run: fn(&Ext80, &Ext80, u16) -> ([Ext80; 2], u16),
}

impl Inst {
    pub fn arity(&self) -> usize {
        match self.shape {
            Shape::Const => 0,
            Shape::Unary | Shape::Unary2 | Shape::Flags1 | Shape::Store | Shape::Load => 1,
            Shape::Binary
            | Shape::BinaryKeep
            | Shape::Flags2
            | Shape::BinaryMem
            | Shape::Compare => 2,
        }
    }
    pub fn results(&self) -> u8 {
        match self.shape {
            Shape::Unary2 => 2,
            Shape::Flags1 | Shape::Flags2 => 0,
            _ => 1,
        }
    }
    /// One execution. A one-operand instruction reads `b` (ST(0)).
    pub fn exec(&self, a: &Ext80, b: &Ext80, cw: u16) -> Out {
        let (r, sw) = (self.run)(a, b, cw);
        // A two-result instruction that pushed nothing (TOP still 7 after the one load) leaves
        // one result: the register it kept.
        let n = match self.shape {
            Shape::Unary2 if (sw >> 11) & 7 != 6 => 1,
            _ => self.results(),
        };
        // TOP (bits 11-13) depends on this harness's stack use, not on the instruction: cleared.
        Out {
            r,
            n,
            sw: sw & !0x3800,
        }
    }
}

macro_rules! inst {
    ($name:literal, Const, $inst:literal) => {
        Inst {
            name: $name,
            shape: Shape::Const,
            run: run!(load0, $inst, ["fstp tbyte ptr [{r0}]"]),
        }
    };
    ($name:literal, Unary, $inst:literal) => {
        Inst {
            name: $name,
            shape: Shape::Unary,
            run: run!(load1, $inst, ["fstp tbyte ptr [{r0}]"]),
        }
    };
    // FPTAN and FSINCOS push nothing when C2 reports an operand outside +-2^63 (SDM vol. 2): the
    // second store runs only when TOP (still in AX from FNSTSW) says two registers are full, 6
    // after one load from FNINIT's 0, so an empty register is never popped.
    ($name:literal, Unary2, $inst:literal) => {
        Inst {
            name: $name,
            shape: Shape::Unary2,
            run: run!(
                load1,
                $inst,
                [
                    "and ax, 0x3800",
                    "cmp ax, 0x3000",
                    "jne 2f",
                    "fstp tbyte ptr [{r1}]",
                    "2:",
                    "fstp tbyte ptr [{r0}]"
                ]
            ),
        }
    };
    ($name:literal, Binary, $inst:literal) => {
        Inst {
            name: $name,
            shape: Shape::Binary,
            run: run!(load2, $inst, ["fstp tbyte ptr [{r0}]"]),
        }
    };
    ($name:literal, BinaryKeep, $inst:literal) => {
        Inst {
            name: $name,
            shape: Shape::BinaryKeep,
            run: run!(load2, $inst, ["fstp tbyte ptr [{r0}]", "fstp st(0)"]),
        }
    };
    ($name:literal, Flags1, $inst:literal) => {
        Inst {
            name: $name,
            shape: Shape::Flags1,
            run: run!(load1, $inst, ["fstp st(0)"]),
        }
    };
    ($name:literal, Flags2, $inst:literal) => {
        Inst {
            name: $name,
            shape: Shape::Flags2,
            run: run!(load2, $inst, ["fstp st(0)", "fstp st(0)"]),
        }
    };
    ($name:literal, BinaryMem, $inst:literal) => {
        Inst {
            name: $name,
            shape: Shape::BinaryMem,
            run: run!(loada, $inst, ["fstp tbyte ptr [{r0}]"]),
        }
    };
    ($name:literal, Load, $inst:literal) => {
        Inst {
            name: $name,
            shape: Shape::Load,
            run: run!(load0, $inst, ["fstp tbyte ptr [{r0}]"]),
        }
    };
    ($name:literal, Compare, $inst:literal) => {
        Inst {
            name: $name,
            shape: Shape::Compare,
            run: run!(
                load2,
                concat!(
                    $inst,
                    "\npushfq\npop rax\nand rax, 0x45\nmov qword ptr [{r0}], rax"
                ),
                ["fstp st(0)", "fstp st(0)"]
            ),
        }
    };
    // A store that pops: the instruction itself empties the stack.
    ($name:literal, Store, $inst:literal) => {
        Inst {
            name: $name,
            shape: Shape::Store,
            run: run!(load1, $inst, []),
        }
    };
}

/// Every instruction the runner knows, in the order the atlas lists them (docs/x87-atlas/INVENTORY.md).
pub static INSTRUCTIONS: &[Inst] = &[
    // A: exactly specified arithmetic (register forms; `a op b`).
    inst!("FADD", Binary, "faddp st(1), st"),
    inst!("FSUB", Binary, "fsubp st(1), st"),
    inst!("FSUBR", Binary, "fsubrp st(1), st"),
    inst!("FMUL", Binary, "fmulp st(1), st"),
    inst!("FDIV", Binary, "fdivp st(1), st"),
    inst!("FDIVR", Binary, "fdivrp st(1), st"),
    inst!("FSQRT", Unary, "fsqrt"),
    // A, memory and integer forms (`a op m`; the reversed forms are `m op a`).
    inst!("FADD.M32", BinaryMem, "fadd dword ptr [{b}]"),
    inst!("FADD.M64", BinaryMem, "fadd qword ptr [{b}]"),
    inst!("FIADD.M16", BinaryMem, "fiadd word ptr [{b}]"),
    inst!("FIADD.M32", BinaryMem, "fiadd dword ptr [{b}]"),
    inst!("FSUB.M32", BinaryMem, "fsub dword ptr [{b}]"),
    inst!("FSUB.M64", BinaryMem, "fsub qword ptr [{b}]"),
    inst!("FISUB.M16", BinaryMem, "fisub word ptr [{b}]"),
    inst!("FISUB.M32", BinaryMem, "fisub dword ptr [{b}]"),
    inst!("FSUBR.M32", BinaryMem, "fsubr dword ptr [{b}]"),
    inst!("FSUBR.M64", BinaryMem, "fsubr qword ptr [{b}]"),
    inst!("FISUBR.M16", BinaryMem, "fisubr word ptr [{b}]"),
    inst!("FISUBR.M32", BinaryMem, "fisubr dword ptr [{b}]"),
    inst!("FMUL.M32", BinaryMem, "fmul dword ptr [{b}]"),
    inst!("FMUL.M64", BinaryMem, "fmul qword ptr [{b}]"),
    inst!("FIMUL.M16", BinaryMem, "fimul word ptr [{b}]"),
    inst!("FIMUL.M32", BinaryMem, "fimul dword ptr [{b}]"),
    inst!("FDIV.M32", BinaryMem, "fdiv dword ptr [{b}]"),
    inst!("FDIV.M64", BinaryMem, "fdiv qword ptr [{b}]"),
    inst!("FIDIV.M16", BinaryMem, "fidiv word ptr [{b}]"),
    inst!("FIDIV.M32", BinaryMem, "fidiv dword ptr [{b}]"),
    inst!("FDIVR.M32", BinaryMem, "fdivr dword ptr [{b}]"),
    inst!("FDIVR.M64", BinaryMem, "fdivr qword ptr [{b}]"),
    inst!("FIDIVR.M16", BinaryMem, "fidivr word ptr [{b}]"),
    inst!("FIDIVR.M32", BinaryMem, "fidivr dword ptr [{b}]"),
    // B: exactly specified, x87-specific.
    inst!("FPREM", BinaryKeep, "fprem"),
    inst!("FPREM1", BinaryKeep, "fprem1"),
    inst!("FRNDINT", Unary, "frndint"),
    inst!("FSCALE", BinaryKeep, "fscale"),
    inst!("FXTRACT", Unary2, "fxtract"),
    inst!("FABS", Unary, "fabs"),
    inst!("FCHS", Unary, "fchs"),
    inst!("FXAM", Flags1, "fxam"),
    inst!("FTST", Flags1, "ftst"),
    inst!("FCOM", Flags2, "fcom st(1)"),
    inst!("FUCOM", Flags2, "fucom st(1)"),
    inst!("FCOMI", Compare, "fcomi st, st(1)"),
    inst!("FUCOMI", Compare, "fucomi st, st(1)"),
    inst!("FLD.M32", Load, "fld dword ptr [{b}]"),
    inst!("FLD.M64", Load, "fld qword ptr [{b}]"),
    inst!("FILD.M16", Load, "fild word ptr [{b}]"),
    inst!("FILD.M32", Load, "fild dword ptr [{b}]"),
    inst!("FILD.M64", Load, "fild qword ptr [{b}]"),
    inst!("FBLD", Load, "fbld tbyte ptr [{b}]"),
    inst!("FSTP.M64", Store, "fstp qword ptr [{r0}]"),
    inst!("FSTP.M32", Store, "fstp dword ptr [{r0}]"),
    inst!("FISTP.M64", Store, "fistp qword ptr [{r0}]"),
    inst!("FISTP.M32", Store, "fistp dword ptr [{r0}]"),
    inst!("FISTP.M16", Store, "fistp word ptr [{r0}]"),
    inst!("FISTTP.M64", Store, "fisttp qword ptr [{r0}]"),
    inst!("FISTTP.M32", Store, "fisttp dword ptr [{r0}]"),
    inst!("FISTTP.M16", Store, "fisttp word ptr [{r0}]"),
    inst!("FBSTP", Store, "fbstp tbyte ptr [{r0}]"),
    // C: constants.
    inst!("FLD1", Const, "fld1"),
    inst!("FLDZ", Const, "fldz"),
    inst!("FLDPI", Const, "fldpi"),
    inst!("FLDL2E", Const, "fldl2e"),
    inst!("FLDL2T", Const, "fldl2t"),
    inst!("FLDLG2", Const, "fldlg2"),
    inst!("FLDLN2", Const, "fldln2"),
    // D: the four DNA Calc reaches.
    inst!("F2XM1", Unary, "f2xm1"),
    inst!("FYL2X", Binary, "fyl2x"),
    inst!("FPATAN", Binary, "fpatan"),
    inst!("FPTAN", Unary2, "fptan"),
    // E: the other transcendentals.
    inst!("FYL2XP1", Binary, "fyl2xp1"),
    inst!("FSIN", Unary, "fsin"),
    inst!("FCOS", Unary, "fcos"),
    inst!("FSINCOS", Unary2, "fsincos"),
];

pub fn inst(name: &str) -> &'static Inst {
    INSTRUCTIONS
        .iter()
        .find(|i| i.name == name)
        .unwrap_or_else(|| panic!("no instruction {name}"))
}

/// CPUID and what the operating system reports: the host fingerprint every output carries.
pub fn fingerprint(microcode_arg: Option<&str>) -> Vec<(String, String)> {
    use core::arch::x86_64::__cpuid;
    let reg_text = |regs: &[u32]| -> String {
        let bytes: Vec<u8> = regs.iter().flat_map(|r| r.to_le_bytes()).collect();
        String::from_utf8_lossy(&bytes)
            .trim_matches(char::from(0))
            .trim()
            .to_string()
    };
    let l0 = __cpuid(0);
    let vendor = reg_text(&[l0.ebx, l0.edx, l0.ecx]);
    let l1 = __cpuid(1);
    let base_family = (l1.eax >> 8) & 0xf;
    let base_model = (l1.eax >> 4) & 0xf;
    let family = if base_family == 0xf {
        base_family + ((l1.eax >> 20) & 0xff)
    } else {
        base_family
    };
    let model = if base_family == 0xf || base_family == 6 {
        base_model | (((l1.eax >> 16) & 0xf) << 4)
    } else {
        base_model
    };
    let stepping = l1.eax & 0xf;
    let hypervisor = (l1.ecx >> 31) & 1 == 1;
    let hv_vendor = if hypervisor {
        let h = __cpuid(0x4000_0000);
        reg_text(&[h.ebx, h.ecx, h.edx])
    } else {
        "-".to_string()
    };
    let max_ext = __cpuid(0x8000_0000).eax;
    let brand = if max_ext >= 0x8000_0004 {
        let mut regs = Vec::new();
        for leaf in 0x8000_0002u32..=0x8000_0004 {
            let r = __cpuid(leaf);
            regs.extend([r.eax, r.ebx, r.ecx, r.edx]);
        }
        reg_text(&regs)
    } else {
        "-".to_string()
    };
    let microcode = microcode_arg
        .map(str::to_string)
        .or_else(os_microcode)
        .unwrap_or_else(|| "unknown".to_string());
    vec![
        ("vendor".into(), vendor),
        ("family".into(), family.to_string()),
        ("model".into(), model.to_string()),
        ("stepping".into(), stepping.to_string()),
        ("cpuid_1_eax".into(), format!("{:08x}", l1.eax)),
        ("brand".into(), brand),
        ("hypervisor".into(), hv_vendor),
        ("microcode".into(), microcode),
        ("os".into(), std::env::consts::OS.to_string()),
    ]
}

/// The microcode revision as the operating system reports it to user mode (Linux: /proc/cpuinfo).
/// On Windows pass `--microcode <hex>` (see docs/x87-atlas/HARNESS.md).
fn os_microcode() -> Option<String> {
    let text = std::fs::read_to_string("/proc/cpuinfo").ok()?;
    let line = text.lines().find(|l| l.starts_with("microcode"))?;
    Some(line.split(':').nth(1)?.trim().to_string())
}
