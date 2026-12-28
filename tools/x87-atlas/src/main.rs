//! The x87 atlas probe runner, first version (dc-gj1cr.2; design in docs/x87-atlas/HARNESS.md).
//!
//!   x87-atlas cpu [--microcode <hex>]         the host fingerprint
//!   x87-atlas search [--model intel|amd] [--only INST] [--seed N] [--draws N]
//!                    [--path PATH] [--phase all|controls|samples] [--focus N]
//!                                             directed rounding, coefficient and boundary probes
//!   x87-atlas settle [--microcode <hex>]      the light probes behind docs/x87-atlas/PLAN.md
//!   x87-atlas canary [--rows <dir>] [--listed <dir>] [--only <INST>] [--microcode <hex>]
//!                                             the longitudinal set: one digest line per
//!                                             (instruction, set, control word), with the rows
//!                                             on which the software x87 equals the hardware
//!                                             --rows writes every row with the hardware's
//!                                             answer; --listed writes the rows on which a
//!                                             software model differs from the hardware
//!                                             (INST cw a b, then hardware, exact, Intel, AMD)
//!   x87-atlas diff <rows-a.tsv> <rows-b.tsv>  the rows on which two hosts differ
//!   x87-atlas selftest                        the runner against facts IEEE 754 fixes
//!   x87-atlas bench                           nanoseconds per call of the four: hardware and models
//!   x87-atlas deep [--only <INST>] [--walks <n>] [--rows <dir>] [--microcode <hex>]
//!                                             the interval probe: 256 walks of 4,096 operands
//!                                             per instruction of the four under RN, RD and RU,
//!                                             one line per walk (deep.rs)
//!   x87-atlas intervals <rows.tsv>            the interval probe on listed argument rows
//!   x87-atlas scan <INST> <a|-> <from> <to> <walks> <steps>
//!                                             short walks spread over a range: where the
//!                                             error jumps (table intervals, path edges)
//!   x87-atlas map [--only <set|INST>] [--rows <n>] [--listed <dir>] [--microcode <hex>]
//!                                             the call shapes of FYL2X and F2XM1, 2^22 rows
//!                                             each under RN, RD and RU (map.rs)
//!   x87-atlas exact < lines                   the software x87's exact values with tail bits
//!
//! A value is 20 lowercase hex digits: 4 of sign and exponent, 16 of significand (the `fstp tbyte`
//! image read from its high byte down). A control word and a status word are 4 hex digits.
//! Canonical rows (LF line ends, TAB separated):
//!   argument row  INST cw a b        (`-` for an operand the instruction does not take)
//!   answer row    r1 r2 sw           (`-` for a result the instruction does not leave)

#[allow(dead_code, clippy::all)]
#[path = "../../../crates/calc-func/src/ported/excel_numeric/soft87.rs"]
mod soft87;

#[allow(dead_code, clippy::all)]
#[path = "../../calc-verdict/src/sha256.rs"]
mod sha256;

#[allow(dead_code)]
#[path = "../../calc-verdict/src/generator/counter.rs"]
mod counter;

mod deep;
mod hw;
mod map;
mod sets;
mod settle;
mod search;

use hw::{INSTRUCTIONS, Inst, Out};
use sha256::sha256_hex;
use soft87::Ext80;
use std::io::Write;

pub const CW_RN: u16 = 0x133F;
pub const CW_RD: u16 = 0x173F;
pub const CW_RU: u16 = 0x1B3F;
pub const CW_RZ: u16 = 0x1F3F;
pub const CW_PC53: u16 = 0x123F;
pub const CW_PC24: u16 = 0x103F;

pub fn ext(neg: bool, exp: i32, sig: u64) -> Ext80 {
    raw(((exp + 16383) as u16) | if neg { 0x8000 } else { 0 }, sig)
}
pub fn raw(se: u16, sig: u64) -> Ext80 {
    let mut b = [0u8; 10];
    b[..8].copy_from_slice(&sig.to_le_bytes());
    b[8..].copy_from_slice(&se.to_le_bytes());
    Ext80(b)
}
pub fn parts(x: &Ext80) -> (u16, u64) {
    (
        u16::from_le_bytes([x.0[8], x.0[9]]),
        u64::from_le_bytes(x.0[..8].try_into().unwrap()),
    )
}
pub fn hex(x: &Ext80) -> String {
    let (se, sig) = parts(x);
    format!("{se:04x}{sig:016x}")
}
pub fn unhex(s: &str) -> Ext80 {
    assert!(s.len() == 20, "bad value {s}");
    raw(
        u16::from_str_radix(&s[..4], 16).unwrap(),
        u64::from_str_radix(&s[4..], 16).unwrap(),
    )
}

/// Whether the software x87 defines the instruction at this operand: its series for F2XM1, FPTAN
/// and FYL2XP1 are written for the documented (or, for FPTAN, the reduced) range only and do not
/// end outside it.
fn soft_defined(name: &str, b: &Ext80) -> bool {
    let (se, sig) = parts(b);
    let e = (se & 0x7fff) as i32 - 16383;
    let special = se & 0x7fff == 0x7fff || sig == 0;
    match name {
        "F2XM1" => special || e < 0 || (e == 0 && sig == 1 << 63),
        "FPTAN" => special || e < 0,
        "FYL2XP1" => special || e < -1,
        _ => true,
    }
}

/// Which software answer to compare with the instruction.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Model {
    Exact,
    Intel,
    Amd,
}

/// The software x87's answer for an instruction it models, or `None`.
pub fn soft(name: &str, a: &Ext80, b: &Ext80, cw: u16) -> Option<Ext80> {
    model(Model::Exact, name, a, b, cw)
}

/// The extended value a memory operand loads as: exact for every finite binary32, binary64,
/// integer and valid packed BCD value. A NaN, and BCD with a digit above 9, are not modelled.
fn mem_value(form: sets::Form, b: &Ext80) -> Option<Ext80> {
    use sets::Form;
    let (se, low) = parts(b);
    let integer = |v: i64| -> Ext80 {
        if v == 0 {
            return raw(0, 0);
        }
        let lz = v.unsigned_abs().leading_zeros();
        ext(v < 0, 63 - lz as i32, v.unsigned_abs() << lz)
    };
    Some(match form {
        Form::F32 => {
            let x = f32::from_bits(low as u32);
            if x.is_nan() {
                return None;
            }
            soft87::ext_from_f64(x as f64)
        }
        Form::F64 => {
            let x = f64::from_bits(low);
            if x.is_nan() {
                return None;
            }
            soft87::ext_from_f64(x)
        }
        Form::I16 => integer(low as u16 as i16 as i64),
        Form::I32 => integer(low as u32 as i32 as i64),
        Form::I64 => integer(low as i64),
        Form::Bcd => {
            let mut v: i64 = 0;
            for k in (0..18).rev() {
                let d = if k < 16 {
                    low >> (4 * k) & 0xf
                } else {
                    (se as u64) >> (4 * (k - 16)) & 0xf
                };
                if d > 9 {
                    return None;
                }
                v = v * 10 + d as i64;
            }
            // The sign is bit 79. Minus zero stays a zero.
            if se & 0x8000 != 0 {
                if v == 0 { raw(0x8000, 0) } else { integer(-v) }
            } else {
                integer(v)
            }
        }
    })
}

/// Instructions with an Intel value model only. Keep both FSINCOS results
/// unless C2 leaves the operand in ST(0) without a push.
fn intel_trig(name: &str, x: &Ext80, cw: u16) -> Option<(Ext80, Option<Ext80>)> {
    use soft87::intel;
    match name {
        "FSIN" => Some((intel::ext_sin(x, cw), None)),
        "FCOS" => Some((intel::ext_cos(x, cw), None)),
        "FSINCOS" => {
            let (sin, cos) = intel::ext_sincos(x, cw);
            let (se, sig) = parts(x);
            let c2 = sig >> 63 != 0 && (0x403e..0x7fff).contains(&(se & 0x7fff));
            Some((sin, (!c2).then_some(cos)))
        }
        _ => None,
    }
}

/// A model's first result, in the same order as the hardware runner.
pub fn model(m: Model, name: &str, a: &Ext80, b: &Ext80, cw: u16) -> Option<Ext80> {
    use soft87::*;
    let i = hw::inst(name);
    if i.shape == hw::Shape::Load {
        return mem_value(sets::form_of(name), b);
    }
    if i.shape == hw::Shape::BinaryMem {
        // `FIADD.M16` is FADD of the loaded integer, `FSUBR.M64` FSUBR of the loaded binary64.
        let base = name.split('.').next().unwrap().replacen("FI", "F", 1);
        let operand = mem_value(sets::form_of(name), b)?;
        return model(m, &base, a, &operand, cw);
    }
    if m == Model::Intel {
        if let Some((first, _)) = intel_trig(name, b, cw) {
            return Some(first);
        }
    }
    // The Intel FPTAN model reduces by its own 66-bit pi, so it answers below 2^63 in magnitude,
    // where the exact and AMD models (no reduction) do not.
    let intel_tan = m == Model::Intel && name == "FPTAN" && {
        let (se, _) = parts(b);
        ((se & 0x7fff) as i32 - 16383) < 63
    };
    if !soft_defined(name, b) && !intel_tan {
        return None;
    }
    Some(match (name, m) {
        ("F2XM1", Model::Intel) => intel::ext_f2xm1(b, cw),
        ("F2XM1", Model::Amd) => amd::ext_f2xm1(b, cw),
        ("FYL2X", Model::Intel) => intel::ext_fyl2x(a, b, cw),
        ("FYL2XP1", Model::Intel) => intel::ext_fyl2xp1(a, b, cw),
        ("FYL2X", Model::Amd) => amd::ext_fyl2x(a, b, cw),
        ("FPATAN", Model::Intel) => intel::ext_fpatan(a, b, cw),
        ("FPATAN", Model::Amd) => amd::ext_fpatan(a, b, cw),
        ("FPTAN", Model::Intel) => intel::ext_tan(b, cw),
        ("FPTAN", Model::Amd) => amd::ext_tan(b, cw),
        ("FADD", _) => ext_add(a, b, cw),
        ("FSUB", _) => ext_sub(a, b, cw),
        ("FSUBR", _) => ext_sub(b, a, cw),
        ("FMUL", _) => ext_mul(a, b, cw),
        ("FDIV", _) => ext_div(a, b, cw),
        ("FDIVR", _) => ext_div(b, a, cw),
        ("FSQRT", _) => ext_sqrt(b, cw),
        ("FRNDINT", _) => ext_rndint(b, cw),
        ("FSCALE", _) => ext_scale(b, a, cw),
        ("FABS", _) => ext_abs(b, cw),
        ("FCHS", _) => ext_chs(b, cw),
        ("F2XM1", _) => ext_f2xm1(b, cw),
        ("FYL2X", _) => ext_fyl2x(a, b, cw),
        ("FYL2XP1", _) => ext_fyl2xp1(a, b, cw),
        ("FPATAN", _) => ext_fpatan(a, b, cw),
        ("FPTAN", _) => ext_tan(b, cw),
        _ => return None,
    })
}

pub fn arg_row(i: &Inst, cw: u16, a: &Ext80, b: &Ext80) -> String {
    let (ha, hb) = match i.arity() {
        0 => ("-".to_string(), "-".to_string()),
        1 => ("-".to_string(), hex(b)),
        _ => (hex(a), hex(b)),
    };
    format!("{}\t{cw:04x}\t{ha}\t{hb}", i.name)
}
pub fn answer_row(o: &Out) -> String {
    let r = |k: u8| {
        if o.n > k {
            hex(&o.r[k as usize])
        } else {
            "-".to_string()
        }
    };
    format!("{}\t{}\t{:04x}", r(0), r(1), o.sw)
}

fn canary(args: &[String]) {
    let mut rows_dir: Option<String> = None;
    let mut listed_dir: Option<String> = None;
    let mut only: Option<String> = None;
    let mut microcode: Option<String> = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--rows" => rows_dir = it.next().cloned(),
            "--listed" => listed_dir = it.next().cloned(),
            "--only" => only = it.next().cloned(),
            "--microcode" => microcode = it.next().cloned(),
            other => panic!("unknown option {other}"),
        }
    }
    let out = std::io::stdout();
    let mut out = out.lock();
    for (k, v) in hw::fingerprint(microcode.as_deref()) {
        writeln!(out, "# {k}\t{v}").unwrap();
    }
    writeln!(out, "# set_version\t{}", sets::VERSION).unwrap();
    writeln!(
        out,
        "inst\tset\tcw\trows\targ_digest\thw_digest\tsoft_rows\texact_equal\tintel_equal\tamd_equal"
    )
    .unwrap();
    for i in INSTRUCTIONS {
        if only.as_deref().is_some_and(|o| o != i.name) {
            continue;
        }
        for set in sets::sets_for(i) {
            for &cw in set.cws {
                let mut args_text = String::from("dnacalc-x87-args/1\n");
                let mut hw_text = String::new();
                let mut equal = [0u64; 3];
                let mut modelled = 0u64;
                let mut intel_only = false;
                let mut listed = String::new();
                let n = set.len();
                for idx in 0..n {
                    let (a, b) = set.at(idx);
                    let o = i.exec(&a, &b, cw);
                    args_text.push_str(&arg_row(i, cw, &a, &b));
                    args_text.push('\n');
                    hw_text.push_str(&answer_row(&o));
                    hw_text.push('\n');
                    // Count FSINCOS only if both values and the push agree.
                    if let Some((first, second)) = intel_trig(i.name, &b, cw) {
                        intel_only = true;
                        modelled += 1;
                        let matches = o.n == 1 + u8::from(second.is_some())
                            && first == o.r[0]
                            && second.is_none_or(|v| v == o.r[1]);
                        equal[1] += u64::from(matches);
                        if !matches && listed_dir.is_some() {
                            let values = |x: &Ext80, y: Option<&Ext80>| match y {
                                Some(y) => format!("{},{}", hex(x), hex(y)),
                                None => hex(x),
                            };
                            listed.push_str(&format!(
                                "{}\t{}\t-\t{}\t-\n",
                                arg_row(i, cw, &a, &b),
                                values(&o.r[0], (o.n == 2).then_some(&o.r[1])),
                                values(&first, second.as_ref()),
                            ));
                        }
                    } else if let Some(exact) = soft(i.name, &a, &b, cw) {
                        modelled += 1;
                        let answers = [
                            exact,
                            model(Model::Intel, i.name, &a, &b, cw).unwrap(),
                            model(Model::Amd, i.name, &a, &b, cw).unwrap(),
                        ];
                        for (k, answer) in answers.iter().enumerate() {
                            equal[k] += (o.n >= 1 && *answer == o.r[0]) as u64;
                        }
                        if listed_dir.is_some() && answers.iter().any(|m| *m != o.r[0]) {
                            listed.push_str(&format!(
                                "{}\t{}\t{}\t{}\t{}\n",
                                arg_row(i, cw, &a, &b),
                                hex(&o.r[0]),
                                hex(&answers[0]),
                                hex(&answers[1]),
                                hex(&answers[2])
                            ));
                        }
                    }
                }
                let arg_digest = sha256_hex(args_text.as_bytes());
                let frame = |answers: &str| {
                    sha256_hex(format!("dnacalc-x87-answers/1\n{arg_digest}\n{answers}").as_bytes())
                };
                let hw_digest = frame(&hw_text);
                let (soft_rows, soft_equal) = if intel_only {
                    (modelled.to_string(), format!("-\t{}\t-", equal[1]))
                } else if modelled > 0 {
                    (
                        modelled.to_string(),
                        equal.map(|e| e.to_string()).join("\t"),
                    )
                } else {
                    ("-".into(), "-\t-\t-".into())
                };
                if let Some(dir) = &listed_dir {
                    if !listed.is_empty() {
                        std::fs::create_dir_all(dir).unwrap();
                        let path = format!("{dir}/{}.{}.{cw:04x}.tsv", i.name, set.name);
                        std::fs::write(path, listed).unwrap();
                    }
                }
                writeln!(
                    out,
                    "{}\t{}\t{cw:04x}\t{n}\t{arg_digest}\t{hw_digest}\t{soft_rows}\t{soft_equal}",
                    i.name, set.name
                )
                .unwrap();
                if let Some(dir) = &rows_dir {
                    std::fs::create_dir_all(dir).unwrap();
                    let path = format!("{dir}/{}.{}.{cw:04x}.tsv", i.name, set.name);
                    let mut text = String::new();
                    for (arg, ans) in args_text.lines().skip(1).zip(hw_text.lines()) {
                        text.push_str(arg);
                        text.push('\t');
                        text.push_str(ans);
                        text.push('\n');
                    }
                    std::fs::write(path, text).unwrap();
                }
            }
        }
    }
}

/// Rows present in both files (same argument columns) whose answers differ.
fn diff(a: &str, b: &str) {
    let read = |p: &str| -> std::collections::BTreeMap<String, String> {
        std::fs::read_to_string(p)
            .unwrap_or_else(|e| panic!("{p}: {e}"))
            .lines()
            .map(|l| {
                let cols: Vec<&str> = l.split('\t').collect();
                (cols[..4].join("\t"), cols[4..].join("\t"))
            })
            .collect()
    };
    let (ra, rb) = (read(a), read(b));
    let mut differing = 0u64;
    let mut common = 0u64;
    for (k, va) in &ra {
        if let Some(vb) = rb.get(k) {
            common += 1;
            if va != vb {
                differing += 1;
                println!("{k}\t{va}\t{vb}");
            }
        }
    }
    eprintln!(
        "{differing} differing of {common} common rows ({} and {} rows)",
        ra.len(),
        rb.len()
    );
}

/// Facts IEEE 754 and the manuals fix, to show the runner reads operands, results and flags right.
fn selftest() {
    search::selftest();
    let one = ext(false, 0, 1 << 63);
    let two = ext(false, 1, 1 << 63);
    let three = ext(false, 1, 3 << 62);
    let run = |n: &str, a: &Ext80, b: &Ext80, cw: u16| hw::inst(n).exec(a, b, cw);
    let mut checks = 0;
    let mut check = |what: &str, ok: bool| {
        assert!(ok, "selftest failed: {what}");
        checks += 1;
    };
    check("1 + 2 = 3, exact, no flags", {
        let o = run("FADD", &one, &two, CW_RN);
        o.r[0] == three && o.sw & 0x3f == 0
    });
    check(
        "3 - 1 = 2 (a - b)",
        run("FSUB", &three, &one, CW_RN).r[0] == two,
    );
    check(
        "1 - 3 = -2 (FSUBR is b - a)",
        run("FSUBR", &three, &one, CW_RN).r[0] == ext(true, 1, 1 << 63),
    );
    let third = run("FDIV", &one, &three, CW_RN);
    check(
        "1 / 3 = 3ffd aaaa...ab: rounded up under RN, PE and C1 set",
        hex(&third.r[0]) == "3ffdaaaaaaaaaaaaaaab" && third.sw & 0x220 == 0x220,
    );
    let third_up = run("FDIV", &one, &three, CW_RU);
    check(
        "1 / 3 under RU is one unit above RZ",
        parts(&third_up.r[0]).1 == parts(&run("FDIV", &one, &three, CW_RZ).r[0]).1 + 1,
    );
    let seventh = run("FDIV", &one, &ext(false, 2, 7 << 61), CW_RN);
    check(
        "1 / 7 = 3ffc 9249...49: rounded down under RN, PE set, C1 clear",
        hex(&seventh.r[0]) == "3ffc9249249249249249" && seventh.sw & 0x220 == 0x020,
    );
    check("FLD1", run("FLD1", &one, &one, CW_RN).r[0] == one);
    check(
        "FLDPI equals the software constant",
        run("FLDPI", &one, &one, CW_RN).r[0] == soft87::ext_pi(),
    );
    check(
        "sqrt(1/0) flags: FDIV by zero sets ZE",
        run("FDIV", &one, &ext(false, -16383, 0), CW_RN).sw & 0x04 != 0,
    );
    check(
        "FSCALE: 3 * 2^2 = 12 (b scaled by a)",
        run("FSCALE", &two, &three, CW_RN).r[0] == ext(false, 3, 3 << 62),
    );
    let x = run("FXTRACT", &one, &three, CW_RN);
    check(
        "FXTRACT 3: exponent 1 (first), significand 1.5 (second)",
        x.r[0] == one && x.r[1] == ext(false, 0, 3 << 62),
    );
    let t = run("FPTAN", &one, &ext(false, -16383, 0), CW_RN);
    check(
        "FPTAN 0: tangent 0 (first), pushed 1.0 (second)",
        t.n == 2 && parts(&t.r[0]) == (0, 0) && t.r[1] == one,
    );
    // SDM vol. 2, FPTAN and FSINCOS: an operand outside +-2^63 sets C2 and stays in ST(0), and
    // nothing is pushed. The runner stores what the stack holds, so one result, the operand: no
    // second store from an empty register (dc-gj1cr.11).
    let big = ext(false, 63, 1 << 63);
    for name in ["FPTAN", "FSINCOS"] {
        let o = run(name, &one, &big, CW_RN);
        check(
            &format!("{name} 2^63: C2 set, the operand kept, nothing pushed"),
            o.n == 1 && o.r[0] == big && o.sw & 0x0400 != 0,
        );
    }
    check(
        "FXAM of +1: C3 C2 C0 = 0 1 0 (normal)",
        run("FXAM", &one, &one, CW_RN).sw & 0x4500 == 0x0400,
    );
    let mem = |bits: u64| raw(0, bits);
    check(
        "FADD m64: 1 + 2.0",
        run("FADD.M64", &one, &mem(2.0f64.to_bits()), CW_RN).r[0] == three,
    );
    check(
        "FSUBR m32: 3.0 - 1",
        run("FSUBR.M32", &one, &mem(3.0f32.to_bits() as u64), CW_RN).r[0] == two,
    );
    check(
        "FIDIV m16: 3 / -1",
        run("FIDIV.M16", &three, &mem(0xffff), CW_RN).r[0] == ext(true, 1, 3 << 62),
    );
    check(
        "FIMUL m32: 1.5 * 2",
        run("FIMUL.M32", &ext(false, 0, 3 << 62), &mem(2), CW_RN).r[0] == three,
    );
    check(
        "FLD m32 of 1.0",
        run("FLD.M32", &one, &mem(1.0f32.to_bits() as u64), CW_RN).r[0] == one,
    );
    check(
        "FILD m64 of -2",
        run("FILD.M64", &one, &mem(-2i64 as u64), CW_RN).r[0] == ext(true, 1, 1 << 63),
    );
    check("FBLD of 3", run("FBLD", &one, &mem(3), CW_RN).r[0] == three);
    let below = run("FCOMI", &two, &one, CW_RN);
    check(
        "FCOMI: ST(0) = 1 below ST(1) = 2 sets CF only",
        parts(&below.r[0]).1 == 0x01,
    );
    check(
        "FCOMI: equal sets ZF only",
        parts(&run("FCOMI", &one, &one, CW_RN).r[0]).1 == 0x40,
    );
    let unordered = run("FUCOMI", &one, &raw(0x7fff, 0xc000_0000_0000_0000), CW_RN);
    check(
        "FUCOMI: a quiet NaN sets ZF, PF, CF and no IE",
        parts(&unordered.r[0]).1 == 0x45 && unordered.sw & 1 == 0,
    );
    let st = run("FSTP.M64", &one, &third.r[0], CW_RN);
    check(
        "FSTP m64 of 1/3",
        parts(&st.r[0]).1 == (1.0f64 / 3.0).to_bits(),
    );
    check(
        "FISTP m32 of 3",
        parts(&run("FISTP.M32", &one, &three, CW_RN).r[0]).1 == 3,
    );
    // The settle tables' order key steps by one between neighbours, across a binade and from the
    // largest denormal to the smallest normal; -0 is a negative result (dc-gj1cr.11).
    check(
        "settle key: 1 - 2^-64 and 1 are neighbours",
        settle::key(&one) - settle::key(&ext(false, -1, u64::MAX)) == 1,
    );
    check(
        "settle key: the largest denormal and the smallest normal are neighbours",
        settle::key(&raw(1, 1 << 63)) - settle::key(&raw(0, u64::MAX >> 1)) == 1,
    );
    check(
        "settle toward zero: RU for a -0 result",
        settle::toward_zero(&raw(0x8000, 0), one, two) == two,
    );
    // Every modelled exact operation equals the hardware on a small sample, under six control words.
    let mut rows = 0u64;
    for name in ["FADD", "FSUB", "FMUL", "FDIV", "FSQRT", "FRNDINT"] {
        let i = hw::inst(name);
        let kind = sets::Kind::Random {
            a: (-40, 40, true),
            b: (-40, 40, name != "FSQRT"),
        };
        let set = sets::Set {
            inst: name,
            name: "selftest",
            kind,
            n: 2000,
            cws: &[],
        };
        for cw in [CW_RN, CW_RD, CW_RU, CW_RZ, CW_PC53, CW_PC24] {
            for idx in 0..set.len() {
                let (a, b) = set.at(idx);
                let o = i.exec(&a, &b, cw);
                assert!(
                    soft(name, &a, &b, cw) == Some(o.r[0]),
                    "{name} {cw:04x} {} {}",
                    hex(&a),
                    hex(&b)
                );
                rows += 1;
            }
        }
    }
    println!("selftest: {checks} fixed facts and {rows} exact-operation rows equal");
}

/// Nanoseconds per call of each of the four on the hardware and in each software model, on
/// in-range random operands under 133f: what the Hybrid and Soft backends pay per call.
fn bench() {
    use std::time::Instant;
    println!("inst\tcalls\thardware_ns\texact_ns\tintel_ns\tamd_ns");
    for name in ["F2XM1", "FYL2X", "FPATAN", "FPTAN"] {
        let i = hw::inst(name);
        let mut set = *sets::sets_for(i)
            .iter()
            .find(|s| s.name == "random")
            .unwrap();
        set.n = 20_000;
        let operands: Vec<(Ext80, Ext80)> = (0..set.len()).map(|k| set.at(k)).collect();
        let mut sink = 0u64;
        let mut time = |f: &dyn Fn(&Ext80, &Ext80) -> Ext80| -> f64 {
            let start = Instant::now();
            for (a, b) in &operands {
                sink ^= parts(&f(a, b)).1;
            }
            start.elapsed().as_nanos() as f64 / operands.len() as f64
        };
        let hardware = time(&|a, b| i.exec(a, b, CW_RN).r[0]);
        let exact = time(&|a, b| model(Model::Exact, name, a, b, CW_RN).unwrap());
        let intel = time(&|a, b| model(Model::Intel, name, a, b, CW_RN).unwrap());
        let amd = time(&|a, b| model(Model::Amd, name, a, b, CW_RN).unwrap());
        println!(
            "{name}\t{}\t{hardware:.0}\t{exact:.0}\t{intel:.0}\t{amd:.0}",
            operands.len()
        );
        std::hint::black_box(sink);
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("cpu") => {
            let microcode = args
                .iter()
                .position(|a| a == "--microcode")
                .and_then(|p| args.get(p + 1));
            for (k, v) in hw::fingerprint(microcode.map(String::as_str)) {
                println!("{k}\t{v}");
            }
        }
        Some("settle") => settle::run(&args[1..]),
        Some("search") => search::run(&args[1..]),
        Some("canary") => canary(&args[1..]),
        Some("diff") => diff(&args[1], &args[2]),
        Some("selftest") => selftest(),
        Some("bench") => bench(),
        Some("deep") => deep::run(&args[1..]),
        Some("intervals") => deep::intervals(&args[1]),
        Some("exact") => deep::exact_cmd(),
        Some("map") => map::run(&args[1..]),
        Some("scan") => deep::scan(&args[1..]),
        _ => eprintln!(
            "usage: x87-atlas cpu [--microcode <hex>] | search [--model intel|amd] [--only INST] [--seed N] [--draws N] [--path PATH] [--phase all|controls|samples] [--focus N] | settle [--microcode <hex>] | canary [--rows <dir>] [--listed <dir>] [--only <INST>] [--microcode <hex>] | diff <a> <b> | selftest | bench | deep [--only <INST>] [--walks <n>] [--rows <dir>] [--microcode <hex>] | intervals <rows.tsv> | exact < lines | map [--only <set>] [--rows <n>] [--listed <dir>] [--seed <n>] [--microcode <hex>] | scan <INST> <a|-> <from> <to> <walks> <steps>"
        ),
    }
}
