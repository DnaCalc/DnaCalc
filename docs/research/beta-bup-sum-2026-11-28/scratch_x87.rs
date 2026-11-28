// lb1 scratch (not committed): sum-program variants on the x87 backend.
// ---------------- sum variants ----------------
use super::{CW as CWX, Ext80, Fpu, Native, ext_one as e1, load as ld, excel_x87_mul};
fn h(s: &str) -> f64 { f64::from_bits(u64::from_str_radix(s.trim_start_matches("0x"), 16).unwrap()) }
fn o(v: f64) -> String { format!("{:016x}", v.to_bits()) }

#[derive(Clone, Copy, Debug)]
pub struct Var {
    pub fam: u8,     // 0 = A (d = r*x*d), 1 = B (c, p separate), 2 = H (Horner)
    pub assoc: u8,   // A: 0 (r*x)*d, 1 r*(x*d), 2 (r*d)*x, 3 ((num*x)*d)/den, 4 ((num*d)*x)/den, 5 (d*x)*r ; H: 0 (r*x)*s 1 r*(x*s)
    pub st_num: bool,
    pub st_ratio: bool,
    pub st_mid: bool,
    pub st_d: bool,  // A: d ; B: c ; H: t
    pub pow: u8,     // B only: 0 ext mult, 1 stored mult, 2 exp(m ln x), 3 crt_pow
    pub st_t: bool,  // B: term stored before add
    pub st_w: bool,
}

fn sx(e: &Ext80, on: bool) -> Ext80 {
    if on { ld(Native::store(e, CWX)) } else { *e }
}

pub fn sum_variant(a: f64, b: f64, x: f64, n: i32, v: &Var) -> f64 {
    let st = |e: &Ext80| ld(Native::store(e, CWX));
    let apb = st(&Native::add(&ld(a), &ld(b), CWX));
    let ap1 = st(&Native::add(&ld(a), &e1(), CWX));
    let lx = ld(x);
    match v.fam {
        0 => {
            let mut d = e1();
            let mut w = e1();
            for i in 1..n {
                let l = ld((i - 1) as f64);
                let num = sx(&Native::add(&apb, &l, CWX), v.st_num);
                let den = sx(&Native::add(&ap1, &l, CWX), v.st_num);
                let t = match v.assoc {
                    3 => {
                        let t = sx(&Native::mul(&num, &lx, CWX), v.st_mid);
                        Native::div(&Native::mul(&t, &d, CWX), &den, CWX)
                    }
                    4 => {
                        let t = sx(&Native::mul(&num, &d, CWX), v.st_mid);
                        Native::div(&Native::mul(&t, &lx, CWX), &den, CWX)
                    }
                    _ => {
                        let r = sx(&Native::div(&num, &den, CWX), v.st_ratio);
                        match v.assoc {
                            0 => Native::mul(&sx(&Native::mul(&r, &lx, CWX), v.st_mid), &d, CWX),
                            1 => Native::mul(&r, &sx(&Native::mul(&lx, &d, CWX), v.st_mid), CWX),
                            2 => Native::mul(&sx(&Native::mul(&r, &d, CWX), v.st_mid), &lx, CWX),
                            _ => Native::mul(&sx(&Native::mul(&d, &lx, CWX), v.st_mid), &r, CWX),
                        }
                    }
                };
                d = sx(&t, v.st_d);
                w = sx(&Native::add(&w, &d, CWX), v.st_w);
            }
            Native::store(&w, CWX)
        }
        1 => {
            let mut c = e1();
            let mut p = e1();
            let mut w = e1();
            let lnx = super::excel_log(x);
            for m in 1..n {
                let k = ld((m - 1) as f64);
                let num = sx(&Native::add(&apb, &k, CWX), v.st_num);
                let den = sx(&Native::add(&ap1, &k, CWX), v.st_num);
                let r = sx(&Native::div(&num, &den, CWX), v.st_ratio);
                c = sx(&Native::mul(&c, &r, CWX), v.st_d);
                p = match v.pow {
                    0 => Native::mul(&p, &lx, CWX),
                    1 => st(&Native::mul(&p, &lx, CWX)),
                    2 => ld(super::excel_exp(excel_x87_mul(m as f64, lnx))),
                    _ => ld(super::crt_pow(x, m as f64)),
                };
                let t = sx(&Native::mul(&c, &p, CWX), v.st_t);
                w = sx(&Native::add(&w, &t, CWX), v.st_w);
            }
            Native::store(&w, CWX)
        }
        _ => {
            let mut s = e1();
            for k in (0..=(n - 2)).rev() {
                let last = k == 0 && v.pow == 1;
                let l = ld(k as f64);
                let num = sx(&Native::add(&apb, &l, CWX), v.st_num);
                let den = sx(&Native::add(&ap1, &l, CWX), v.st_num);
                let r = sx(&Native::div(&num, &den, CWX), v.st_ratio);
                let mid = v.st_mid && !last;
                let t = match v.assoc {
                    0 => Native::mul(&sx(&Native::mul(&r, &lx, CWX), mid), &s, CWX),
                    1 => Native::mul(&r, &sx(&Native::mul(&lx, &s, CWX), mid), CWX),
                    _ => Native::mul(&sx(&Native::mul(&r, &s, CWX), mid), &lx, CWX),
                };
                let t = sx(&t, v.st_d && !last);
                s = sx(&Native::add(&e1(), &t, CWX), v.st_w);
            }
            Native::store(&s, CWX)
        }
    }
}

pub fn all_variants() -> Vec<Var> {
    let mut out = Vec::new();
    let bs = [false, true];
    for &st_num in &bs { for &st_ratio in &bs { for &st_mid in &bs { for &st_d in &bs { for &st_w in &bs {
        for assoc in 0..6u8 {
            if (assoc == 3 || assoc == 4) && st_ratio { continue; }
            out.push(Var { fam: 0, assoc, st_num, st_ratio, st_mid, st_d, pow: 0, st_t: false, st_w });
        }
        for pow in 0..4u8 { for &st_t in &bs {
            if st_mid { continue; }
            out.push(Var { fam: 1, assoc: 0, st_num, st_ratio, st_mid, st_d, pow, st_t, st_w });
        }}
        for assoc in 0..3u8 { for pow in 0..2u8 {
            out.push(Var { fam: 2, assoc, st_num, st_ratio, st_mid, st_d, pow, st_t: false, st_w });
        }}
    }}}}}
    out
}

#[test]
#[ignore]
fn lb1_sum_variants() {
    let inp = std::env::var("SCRATCH_IN").unwrap();
    let outp = std::env::var("SCRATCH_OUT").unwrap();
    let text = std::fs::read_to_string(inp).unwrap();
    let vars = all_variants();
    let mut out = String::new();
    out.push_str(&vars.iter().map(|v| format!("f{}a{}n{}r{}m{}d{}p{}t{}w{}", v.fam, v.assoc, v.st_num as u8, v.st_ratio as u8, v.st_mid as u8, v.st_d as u8, v.pow, v.st_t as u8, v.st_w as u8)).collect::<Vec<_>>().join(" "));
    out.push('\n');
    for line in text.lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() < 3 { continue; }
        let (a, b, x) = (h(parts[0]), h(parts[1]), h(parts[2]));
        out.push_str(&vars.iter().map(|v| o(sum_variant(a, b, x, 20, v))).collect::<Vec<_>>().join(" "));
        out.push('\n');
    }
    std::fs::write(outp, out).unwrap();
}

// ---------------- run 2: Horner over c0..c(n-2) plus the last term ----------------
fn coef_array(a: f64, b: f64, n: usize) -> Vec<f64> {
    let st = |e: &Ext80| Native::store(e, CWX);
    let apb = st(&Native::add(&ld(a), &ld(b), CWX));
    let ap1 = st(&Native::add(&ld(a), &e1(), CWX));
    let mut c = vec![1.0f64; n];
    for m in 1..n {
        let k = (m - 1) as f64;
        let num = st(&Native::add(&ld(apb), &ld(k), CWX));
        let den = st(&Native::add(&ld(ap1), &ld(k), CWX));
        let r = st(&Native::div(&ld(num), &ld(den), CWX));
        c[m] = st(&Native::mul(&ld(c[m - 1]), &ld(r), CWX));
    }
    c
}
fn horner_head(c: &[f64], x: f64, n: usize) -> f64 {
    let st = |e: &Ext80| Native::store(e, CWX);
    let mut s = c[n - 2];
    for m in (0..n - 2).rev() {
        let p = st(&Native::mul(&ld(x), &ld(s), CWX));
        s = st(&Native::add(&ld(c[m]), &ld(p), CWX));
    }
    s
}
pub fn sum_a_variants(a: f64, b: f64, x: f64, n: usize) -> Vec<f64> {
    let st = |e: &Ext80| Native::store(e, CWX);
    let c = coef_array(a, b, n);
    let s = horner_head(&c, x, n);
    let m = (n - 1) as f64;
    let lnx = super::excel_log(x);
    let p_chain = super::excel_exp(excel_x87_mul(m, lnx));
    let p_direct = super::excel_pow_x87_direct(x, m);
    let mut pe = e1();
    for _ in 0..(n - 1) { pe = Native::mul(&pe, &ld(x), CWX); }
    let p_mul = st(&pe);
    let mut out = Vec::new();
    for p in [p_chain, p_direct, p_mul] {
        // stored product, then add
        let t = st(&Native::mul(&ld(c[n - 1]), &ld(p), CWX));
        out.push(st(&Native::add(&ld(s), &ld(t), CWX)));
        // register product, then add
        out.push(st(&Native::add(&ld(s), &Native::mul(&ld(c[n - 1]), &ld(p), CWX), CWX)));
    }
    // extended exact-ish power times c, register
    out.push(st(&Native::add(&ld(s), &Native::mul(&ld(c[n - 1]), &pe, CWX), CWX)));
    out
}

#[test]
#[ignore]
fn lb1_sum_a() {
    let inp = std::env::var("SCRATCH_IN").unwrap();
    let outp = std::env::var("SCRATCH_OUT").unwrap();
    let text = std::fs::read_to_string(inp).unwrap();
    let mut out = String::from("chain_st chain_reg direct_st direct_reg mul_st mul_reg ext_reg\n");
    for line in text.lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() < 3 { continue; }
        let (a, b, x) = (h(parts[0]), h(parts[1]), h(parts[2]));
        let n: usize = if parts.len() > 3 { parts[3].parse().unwrap() } else { 20 };
        out.push_str(&sum_a_variants(a, b, x, n).iter().map(|v| o(*v)).collect::<Vec<_>>().join(" "));
        out.push('\n');
    }
    std::fs::write(outp, out).unwrap();
}

// ---------------- run 2: split form: Horner over terms 0..kk-1, then forward terms kk..n-1 as c_i * exp(i ln x) ----------------
fn coef_array_h(a: f64, b: f64, n: usize) -> Vec<f64> {
    let st = |e: &Ext80| Native::store(e, CWX);
    let apb = st(&Native::add(&ld(a), &ld(b), CWX));
    let ap1 = st(&Native::add(&ld(a), &e1(), CWX));
    let mut c = vec![1.0f64; n];
    for m in 1..n {
        let (num, den) = if m == 1 { (apb, ap1) } else {
            let i = ld(m as f64);
            (st(&Native::sub(&ld(st(&Native::add(&ld(apb), &i, CWX))), &e1(), CWX)),
             st(&Native::sub(&ld(st(&Native::add(&ld(ap1), &i, CWX))), &e1(), CWX)))
        };
        let r = st(&Native::div(&ld(num), &ld(den), CWX));
        c[m] = st(&Native::mul(&ld(c[m - 1]), &ld(r), CWX));
    }
    c
}
pub fn sum_split(a: f64, b: f64, x: f64, n: usize, kk: usize) -> f64 {
    let st = |e: &Ext80| Native::store(e, CWX);
    let c = coef_array_h(a, b, n);
    let lnx = super::excel_log(x);
    let (mut w, start) = if kk >= 1 {
        let mut s = c[kk - 1];
        for m in (0..kk - 1).rev() {
            let p = st(&Native::mul(&ld(x), &ld(s), CWX));
            s = st(&Native::add(&ld(c[m]), &ld(p), CWX));
        }
        (s, kk)
    } else { (1.0, 1) };
    for i in start..n {
        let p = super::excel_exp(excel_x87_mul(i as f64, lnx));
        let t = st(&Native::mul(&ld(c[i]), &ld(p), CWX));
        w = st(&Native::add(&ld(w), &ld(t), CWX));
    }
    w
}

#[test]
#[ignore]
fn lb1_sum_split() {
    let inp = std::env::var("SCRATCH_IN").unwrap();
    let outp = std::env::var("SCRATCH_OUT").unwrap();
    let text = std::fs::read_to_string(inp).unwrap();
    let mut out = String::new();
    for line in text.lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() < 5 { continue; }
        let (a, b, x) = (h(parts[0]), h(parts[1]), h(parts[2]));
        let n: usize = parts[3].parse().unwrap();
        let ks: Vec<usize> = parts[4..].iter().map(|s| s.parse().unwrap()).collect();
        out.push_str(&ks.iter().map(|k| o(sum_split(a, b, x, n, (*k).min(n - 1)))).collect::<Vec<_>>().join(" "));
        out.push('\n');
    }
    std::fs::write(outp, out).unwrap();
}
