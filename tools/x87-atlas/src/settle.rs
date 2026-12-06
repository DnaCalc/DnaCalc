//! The light probes that settle what docs/x87-atlas/PLAN.md needs to know about a host: whether
//! each instruction honours precision and rounding control, what C1 and PE report, how the
//! special encodings and NaN pairs come out, the constants under each control word, and the
//! operands outside the documented ranges. A few seconds of one core.

use crate::hw::{self, INSTRUCTIONS, Inst, Shape};
use crate::sets::{self, Kind, SPECIALS, Set};
use crate::soft87::Ext80;
use crate::{CW_PC24, CW_PC53, CW_RD, CW_RN, CW_RU, CW_RZ, ext, hex, parts, raw, soft};

const N: u64 = 20_000;

/// A finite value as a signed integer that orders like the value and steps by one between
/// neighbours: the explicit integer bit is dropped, so a binade and the denormal-to-normal
/// boundary are contiguous (a pseudo-denormal is not ordered).
pub fn key(x: &Ext80) -> i128 {
    let (se, sig) = parts(x);
    let mag = (((se & 0x7fff) as i128) << 63) | (sig & 0x7fff_ffff_ffff_ffff) as i128;
    if se & 0x8000 != 0 { -mag } else { mag }
}

/// Of a row's RD and RU results, the rounding toward zero: RD for a positive RN result, RU for a
/// negative one, read from the sign bit (a -0 result is negative).
pub fn toward_zero(rn: &Ext80, rd: Ext80, ru: Ext80) -> Ext80 {
    if parts(rn).0 & 0x8000 == 0 { rd } else { ru }
}

fn flags(sw: u16) -> String {
    let mut s = String::new();
    for (bit, name) in [
        (0x01, "IE"),
        (0x02, "DE"),
        (0x04, "ZE"),
        (0x08, "OE"),
        (0x10, "UE"),
        (0x20, "PE"),
        (0x40, "SF"),
    ] {
        if sw & bit != 0 {
            s.push_str(name);
            s.push(' ');
        }
    }
    for (bit, name) in [
        (0x0100, "C0"),
        (0x0200, "C1"),
        (0x0400, "C2"),
        (0x4000, "C3"),
    ] {
        if sw & bit != 0 {
            s.push_str(name);
            s.push(' ');
        }
    }
    if s.is_empty() {
        "-".into()
    } else {
        s.trim_end().to_string()
    }
}

/// The settle probes cover the register forms; the memory forms and loads are in the canary.
fn random_set(i: &Inst) -> Option<Set> {
    if matches!(i.shape, Shape::BinaryMem | Shape::Load | Shape::Compare)
        || i.name.starts_with("FISTTP.M1")
        || i.name == "FISTTP.M32"
    {
        return None;
    }
    let mut set = *sets::sets_for(i).iter().find(|s| s.name == "random")?;
    set.n = N;
    Some(set)
}

fn control_words() {
    println!(
        "## Precision and rounding control, {N} random in-range operands per instruction (first result)"
    );
    println!(
        "{}",
        [
            "inst",
            "pc53_differs",
            "pc53_low11_zero",
            "pc24_differs",
            "pc24_low40_zero",
            "rd_ne_rn",
            "ru_ne_rn",
            "rz_ne_rn",
            "order_violations",
            "ru_minus_rd_0",
            "_1",
            "_2plus",
            "rz_not_toward_zero",
            "soft_eq_rn",
            "soft_eq_rd",
            "soft_eq_ru",
            "soft_eq_rz",
            "soft_eq_pc53",
        ]
        .join("\t")
    );
    for i in INSTRUCTIONS {
        let transcendental = matches!(
            i.name,
            "F2XM1" | "FYL2X" | "FPATAN" | "FPTAN" | "FYL2XP1" | "FSIN" | "FCOS" | "FSINCOS"
        );
        if !(transcendental || matches!(i.name, "FADD" | "FDIV" | "FSQRT" | "FSCALE" | "FRNDINT")) {
            continue;
        }
        let set = random_set(i).unwrap();
        let mut c = [0u64; 17];
        for idx in 0..set.len() {
            let (a, b) = set.at(idx);
            let r = |cw| i.exec(&a, &b, cw).r[0];
            let (rn, rd, ru, rz, p53, p24) = (
                r(CW_RN),
                r(CW_RD),
                r(CW_RU),
                r(CW_RZ),
                r(CW_PC53),
                r(CW_PC24),
            );
            c[0] += (p53 != rn) as u64;
            c[1] += (parts(&p53).1 & 0x7ff == 0) as u64;
            c[2] += (p24 != rn) as u64;
            c[3] += (parts(&p24).1 & 0xff_ffff_ffff == 0) as u64;
            c[4] += (rd != rn) as u64;
            c[5] += (ru != rn) as u64;
            c[6] += (rz != rn) as u64;
            c[7] += !(key(&rd) <= key(&rn) && key(&rn) <= key(&ru)) as u64;
            match key(&ru) - key(&rd) {
                0 => c[8] += 1,
                1 => c[9] += 1,
                _ => c[10] += 1,
            }
            let toward_zero = toward_zero(&rn, rd, ru);
            c[11] += (rz != toward_zero) as u64;
            for (slot, cw, hwr) in [
                (12, CW_RN, rn),
                (13, CW_RD, rd),
                (14, CW_RU, ru),
                (15, CW_RZ, rz),
                (16, CW_PC53, p53),
            ] {
                if soft(i.name, &a, &b, cw) == Some(hwr) {
                    c[slot] += 1;
                }
            }
        }
        let modelled = soft(
            i.name,
            &ext(false, -3, 1 << 63),
            &ext(false, -3, 1 << 63),
            CW_RN,
        )
        .is_some();
        let cols: Vec<String> = c
            .iter()
            .enumerate()
            .map(|(k, v)| {
                if k >= 12 && !modelled {
                    "-".into()
                } else {
                    v.to_string()
                }
            })
            .collect();
        println!("{}\t{}", i.name, cols.join("\t"));
    }
}

fn c1_and_pe() {
    println!(
        "\n## PE and C1 under round to nearest, {N} random in-range operands (C1 against the software x87's truncation of the exact value, then row by row against the hardware's RZ result, and on rows where RD equals RU)"
    );
    println!(
        "inst\tpe_set\tc1_set\tc1_and_above_trunc\tc1_and_at_trunc\tno_c1_and_above_trunc\tno_c1_and_at_trunc\tother\tc1_is_rn_ne_hw_rz\trd_eq_ru\tc1_on_rd_eq_ru"
    );
    for i in INSTRUCTIONS {
        if random_set(i).is_none() {
            continue;
        }
        if soft(
            i.name,
            &ext(false, -3, 1 << 63),
            &ext(false, -3, 1 << 63),
            CW_RN,
        )
        .is_none()
            || matches!(i.name, "FABS" | "FCHS" | "FSUBR" | "FDIVR" | "FSUB")
        {
            continue;
        }
        let set = random_set(i).unwrap();
        let mut c = [0u64; 10];
        for idx in 0..set.len() {
            let (a, b) = set.at(idx);
            let o = i.exec(&a, &b, CW_RN);
            let hw = |cw| i.exec(&a, &b, cw).r[0];
            let (rz, rd, ru) = (hw(CW_RZ), hw(CW_RD), hw(CW_RU));
            let trunc = soft(i.name, &a, &b, CW_RZ).unwrap();
            let pe = o.sw & 0x20 != 0;
            let c1 = o.sw & 0x200 != 0;
            c[0] += pe as u64;
            c[1] += c1 as u64;
            let d = key(&o.r[0]).abs() - key(&trunc).abs();
            match (c1, d) {
                (true, 1) => c[2] += 1,
                (true, 0) => c[3] += 1,
                (false, 1) => c[4] += 1,
                (false, 0) => c[5] += 1,
                _ => c[6] += 1,
            }
            // Row by row against the hardware's own rounding toward zero, and C1 where the
            // directed results coincide.
            c[7] += (c1 == (o.r[0] != rz)) as u64;
            if rd == ru {
                c[8] += 1;
                c[9] += c1 as u64;
            }
        }
        println!("{}\t{}", i.name, c.map(|v| v.to_string()).join("\t"));
    }
}

fn specials() {
    println!(
        "\n## Special encodings under 133f: operand -> result(s) and flags (the other operand of a two-operand instruction is 1.0)"
    );
    let classes: &[(&str, u16, u64)] = &[
        ("denormal", 0x0000, 0x0000_0000_0000_0001),
        ("pseudo-denormal", 0x0000, 0x8000_0000_0000_0000),
        ("unnormal", 0x3fff, 0x4000_0000_0000_0000),
        ("pseudo-zero", 0x3fff, 0x0000_0000_0000_0000),
        ("pseudo-infinity", 0x7fff, 0x0000_0000_0000_0000),
        ("pseudo-NaN", 0x7fff, 0x0000_0000_0000_0001),
        ("SNaN", 0x7fff, 0x8000_0000_0000_0001),
        ("QNaN+payload", 0x7fff, 0xc000_0000_0000_0001),
        ("-QNaN+payload", 0xffff, 0xe000_0000_0000_0123),
        ("-0", 0x8000, 0x0000_0000_0000_0000),
        ("+inf", 0x7fff, 0x8000_0000_0000_0000),
        ("-inf", 0xffff, 0x8000_0000_0000_0000),
    ];
    let one = ext(false, 0, 1 << 63);
    println!("inst\tposition\tclass\toperand\tr1\tr2\tflags");
    for name in [
        "FADD",
        "FMUL",
        "FDIV",
        "FSQRT",
        "FRNDINT",
        "FSCALE",
        "FPREM1",
        "FXTRACT",
        "FXAM",
        "FSTP.M64",
        "FISTP.M32",
        "F2XM1",
        "FYL2X",
        "FPATAN",
        "FPTAN",
        "FYL2XP1",
        "FSIN",
        "FCOS",
        "FSINCOS",
    ] {
        let i = hw::inst(name);
        for (class, se, sig) in classes {
            let v = raw(*se, *sig);
            let positions: &[&str] = if i.arity() == 2 {
                &["st1", "st0"]
            } else {
                &["st0"]
            };
            for pos in positions {
                let (a, b) = if *pos == "st1" { (v, one) } else { (one, v) };
                let o = i.exec(&a, &b, CW_RN);
                let r = |k: u8| {
                    if o.n > k {
                        hex(&o.r[k as usize])
                    } else {
                        "-".into()
                    }
                };
                println!(
                    "{name}\t{pos}\t{class}\t{}\t{}\t{}\t{}",
                    hex(&v),
                    r(0),
                    r(1),
                    flags(o.sw)
                );
            }
        }
    }
}

fn nan_pairs() {
    println!("\n## Which NaN comes out of two (ST(1), ST(0)) under 133f");
    let q_small = raw(0x7fff, 0xc000_0000_0000_0001);
    let q_large = raw(0x7fff, 0xc000_0000_0000_0002);
    let q_neg_small = raw(0xffff, 0xc000_0000_0000_0001);
    let s_small = raw(0x7fff, 0x8000_0000_0000_0001);
    let s_large = raw(0x7fff, 0xa000_0000_0000_0007);
    let s_mid = raw(0x7fff, 0x8000_0000_0000_0002);
    let pairs: &[(&str, Ext80, Ext80)] = &[
        ("q1,q2", q_small, q_large),
        ("q2,q1", q_large, q_small),
        ("-q1,q1", q_neg_small, q_small),
        ("q1,-q1", q_small, q_neg_small),
        ("s7,q1", s_large, q_small),
        ("q1,s7", q_small, s_large),
        ("s1,q2", s_small, q_large),
        ("q2,s1", q_large, s_small),
        ("s1,s2", s_small, s_mid),
        ("s2,s1", s_mid, s_small),
    ];
    println!("inst\tpair\tst1\tst0\tresult\tflags");
    for name in [
        "FADD", "FMUL", "FDIV", "FPREM1", "FSCALE", "FYL2X", "FPATAN", "FYL2XP1",
    ] {
        let i = hw::inst(name);
        for (label, a, b) in pairs {
            let o = i.exec(a, b, CW_RN);
            println!(
                "{name}\t{label}\t{}\t{}\t{}\t{}",
                hex(a),
                hex(b),
                hex(&o.r[0]),
                flags(o.sw)
            );
        }
    }
}

fn constants() {
    println!("\n## The constants under each control word");
    println!("inst\t133f(RN)\t173f(RD)\t1b3f(RU)\t1f3f(RZ)\t123f(PC53)\t103f(PC24)");
    let one = ext(false, 0, 1 << 63);
    for i in INSTRUCTIONS.iter().filter(|i| i.shape == Shape::Const) {
        let v: Vec<String> = [CW_RN, CW_RD, CW_RU, CW_RZ, CW_PC53, CW_PC24]
            .iter()
            .map(|&cw| hex(&i.exec(&one, &one, cw).r[0]))
            .collect();
        println!("{}\t{}", i.name, v.join("\t"));
    }
}

fn out_of_range() {
    println!("\n## Operands outside the documented ranges, and the domain edges, under 133f");
    println!("inst\tst1\tst0\tr1\tr2\tflags");
    let one = ext(false, 0, 1 << 63);
    let f = |x: f64| crate::soft87::ext_from_f64(x);
    let big63 = ext(false, 63, 1 << 63);
    let below63 = ext(false, 62, u64::MAX);
    let cases: Vec<(&str, Ext80, Ext80)> = vec![
        ("F2XM1", one, f(1.0)),
        ("F2XM1", one, f(-1.0)),
        ("F2XM1", one, ext(false, 0, (1 << 63) | 1)),
        ("F2XM1", one, f(1.5)),
        ("F2XM1", one, f(-1.5)),
        ("F2XM1", one, f(2.0)),
        ("F2XM1", one, f(-2.0)),
        ("F2XM1", one, f(10.0)),
        ("F2XM1", one, f(-10.0)),
        ("F2XM1", one, f(100.0)),
        ("F2XM1", one, f(-100.0)),
        ("F2XM1", one, big63),
        ("F2XM1", one, f(1e-30)),
        ("FYL2XP1", one, f(0.29)),
        ("FYL2XP1", one, f(0.3)),
        ("FYL2XP1", one, f(0.5)),
        ("FYL2XP1", one, f(1.0)),
        ("FYL2XP1", one, f(3.0)),
        ("FYL2XP1", one, f(-0.3)),
        ("FYL2XP1", one, f(-0.5)),
        ("FYL2XP1", one, f(-1.0)),
        ("FYL2XP1", one, f(-2.0)),
        ("FYL2X", one, f(-1.0)),
        ("FYL2X", one, f(0.0)),
        ("FYL2X", f(0.0), f(0.0)),
        ("FYL2X", f(0.0), f(1.0)),
        ("FYL2X", f(-1.0), f(0.0)),
        ("FYL2X", f(3.0), f(8.0)),
        ("FYL2X", f(0.1), f(0.25)),
        ("FPATAN", f(0.0), f(0.0)),
        ("FPATAN", f(-0.0), f(-0.0)),
        ("FPATAN", f(0.0), f(-1.0)),
        ("FPATAN", f(1.0), f(0.0)),
        ("FPATAN", f(1.0), f(1.0)),
        ("FPTAN", one, below63),
        ("FPTAN", one, big63),
        ("FSIN", one, below63),
        ("FSIN", one, big63),
        ("FCOS", one, big63),
        ("FSINCOS", one, big63),
        ("FPTAN", one, raw(0x3fff, 0xc90f_daa2_2168_c235)),
        ("FSIN", one, raw(0x4000, 0xc90f_daa2_2168_c235)),
        ("FCOS", one, raw(0x3fff, 0xc90f_daa2_2168_c235)),
        (
            "FPREM1",
            f(3.0),
            ext(false, 70, 0xdead_beef_dead_beef | 1 << 63),
        ),
        (
            "FPREM",
            f(3.0),
            ext(false, 70, 0xdead_beef_dead_beef | 1 << 63),
        ),
        ("FPREM1", f(3.0), f(10.0)),
        ("FPREM", f(3.0), f(10.0)),
        ("FSCALE", f(1e6), f(1.5)),
        ("FSCALE", f(-1e6), f(1.5)),
        ("FSCALE", f(0.75), f(1.5)),
        ("FSCALE", f(-16400.0), f(1.5)),
        ("FBSTP", one, f(1e18)),
        ("FBSTP", one, f(-123456789.5)),
        ("FISTP.M16", one, f(40000.0)),
        ("FISTP.M32", one, f(3e9)),
        ("FISTP.M64", one, f(1e19)),
    ];
    for (name, a, b) in cases {
        let i = hw::inst(name);
        let o = i.exec(&a, &b, CW_RN);
        let r = |k: u8| {
            if o.n > k {
                hex(&o.r[k as usize])
            } else {
                "-".into()
            }
        };
        let sa = if i.arity() == 2 { hex(&a) } else { "-".into() };
        println!(
            "{name}\t{sa}\t{}\t{}\t{}\t{}",
            hex(&b),
            r(0),
            r(1),
            flags(o.sw)
        );
    }
}

fn denormal_flag() {
    println!(
        "\n## DE on a denormal operand (0000 0000000000000001 in ST(0); 1.0 in ST(1)) and tiny results"
    );
    println!("inst\tr1\tflags");
    let one = ext(false, 0, 1 << 63);
    let den = raw(0, 1);
    for name in [
        "FADD", "FMUL", "FSQRT", "F2XM1", "FYL2X", "FPATAN", "FPTAN", "FYL2XP1", "FSIN", "FCOS",
        "FSINCOS", "FRNDINT", "FXTRACT", "FSCALE", "FPREM1",
    ] {
        let i = hw::inst(name);
        let o = i.exec(&one, &den, CW_RN);
        println!("{name}\t{}\t{}", hex(&o.r[0]), flags(o.sw));
    }
}

fn repeat() {
    let mut differing = 0u64;
    let mut rows = 0u64;
    for i in INSTRUCTIONS {
        let Some(set) = random_set(i) else { continue };
        for idx in 0..2000 {
            let (a, b) = set.at(idx);
            let (x, y) = (i.exec(&a, &b, CW_RN), i.exec(&a, &b, CW_RN));
            rows += 1;
            differing += (x.r != y.r || x.sw != y.sw) as u64;
        }
    }
    println!(
        "\n## Repeat: {differing} of {rows} executions gave a different result or status word the second time"
    );
    let _ = Kind::Special;
    let _ = SPECIALS;
}

/// `settle [--microcode HEX]`: the microcode revision as the host reports it, where the tool cannot
/// read it (Windows; docs/x87-atlas/HARNESS.md).
pub fn run(args: &[String]) {
    let mut microcode: Option<&str> = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--microcode" => microcode = it.next().map(String::as_str),
            other => panic!("unknown option {other}"),
        }
    }
    for (k, v) in hw::fingerprint(microcode) {
        println!("# {k}\t{v}");
    }
    control_words();
    c1_and_pe();
    specials();
    nan_pairs();
    constants();
    out_of_range();
    denormal_flag();
    repeat();
}
