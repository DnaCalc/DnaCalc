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
