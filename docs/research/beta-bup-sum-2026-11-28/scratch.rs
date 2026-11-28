// lb1 scratch probe (not committed). Reads SCRATCH_IN lines "cmd hex hex ...", writes SCRATCH_OUT.
use super::*;
use crate::ported::excel_numeric::{
    excel_beta_up_sum, excel_log, excel_log1p_times, excel_x87_div, excel_x87_mul,
};

fn h(s: &str) -> f64 {
    f64::from_bits(u64::from_str_radix(s.trim_start_matches("0x"), 16).unwrap())
}
fn o(v: f64) -> String {
    format!("{:016x}", v.to_bits())
}

#[test]
#[ignore]
fn lb1_scratch_probe() {
    let inp = std::env::var("SCRATCH_IN").unwrap();
    let outp = std::env::var("SCRATCH_OUT").unwrap();
    let text = std::fs::read_to_string(inp).unwrap();
    let mut out = String::new();
    let eps0 = bratio_spmpar1();
    for line in text.lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.is_empty() {
            continue;
        }
        if parts[0] == "callx" {
            LB1_BUP.with(|v| v.borrow_mut().clear());
            let r = call_fn(parts[1], &parts[2..]);
            let rec: Vec<String> = LB1_BUP.with(|v| v.borrow().iter().map(|x| o(*x)).collect());
            out.push_str(&r);
            for t in rec { out.push(' '); out.push_str(&t); }
            out.push('\n');
            continue;
        }
        if parts[0] == "call" {
            out.push_str(&call_fn(parts[1], &parts[2..]));
            out.push('\n');
            continue;
        }
        let v: Vec<f64> = parts[1..].iter().map(|s| h(s)).collect();
        let mut r: Vec<f64> = Vec::new();
        match parts[0] {
            // a (large), b (<=1), x, y
            "bup140" => {
                let (a, b, x, y) = (v[0], v[1], v[2], v[3]);
                let density = crate::ported::discrete_dist::beta_density_at(x, y, a, b).unwrap_or(f64::NAN);
                let xy = excel_x87_mul(x, y);
                let scale = excel_x87_div(xy, a);
                let first = excel_x87_mul(scale, density);
                let sum = excel_beta_up_sum(a, b, x, y, 20);
                let w = excel_x87_mul(first, sum);
                let prod0 = bratio_bgrat_checked(a + 20.0, b, x, y, 0.0, eps0).map(|t| t.0).unwrap_or(f64::NAN);
                let total = bratio_bgrat_checked(a + 20.0, b, x, y, w, eps0).map(|t| t.0).unwrap_or(f64::NAN);
                let full = bratio(a, b, x, y).0;
                let lnx = excel_log(x);
                let l1p = excel_log1p_times(1.0, -x);
                let lnb = excel_ln_beta(a, b);
                r.extend([density, xy, scale, first, sum, w, prod0, total, full, lnx, l1p, lnb]);
            }
            // x a b -> cdf pdf
            "beta" => {
                let (x, a, b) = (v[0], v[1], v[2]);
                let cdf = crate::ported::beta_gamma_stats_family::beta_dist_kernel(x, a, b, true, 0.0, 1.0)
                    .unwrap_or(f64::NAN);
                let pdf = crate::ported::beta_gamma_stats_family::beta_dist_kernel(x, a, b, false, 0.0, 1.0)
                    .unwrap_or(f64::NAN);
                r.extend([cdf, pdf]);
            }
            // a b x y -> bratio pair
            "bratio" => {
                let (w, w1) = bratio(v[0], v[1], v[2], v[3]);
                r.extend([w, w1]);
            }
            _ => panic!("unknown cmd {}", parts[0]),
        }
        out.push_str(&r.iter().map(|x| o(*x)).collect::<Vec<_>>().join(" "));
        out.push('\n');
    }
    std::fs::write(outp, out).unwrap();
}


fn call_fn(name: &str, args: &[&str]) -> String {
    use crate::value::{CalcValue, NumericMode};
    use crate::{EvalServices, FunctionCallScratch, Notation, PreparedArguments, catalogue, invoke};
    struct SliceArgs<'a>(&'a [CalcValue]);
    impl PreparedArguments for SliceArgs<'_> {
        fn count(&self) -> usize { self.0.len() }
        fn argument(&mut self, index: usize) -> CalcValue { self.0[index].clone() }
    }
    let vals: Vec<CalcValue> = args.iter().map(|s| match *s {
        "T" => CalcValue::logical(true),
        "F" => CalcValue::logical(false),
        _ => CalcValue::number(h(s)),
    }).collect();
    let target = match catalogue().resolve_surface(Notation::Call, name) { Ok(t) => t, Err(_) => return "E:unknown".to_string() };
    let mut prepared = SliceArgs(&vals);
    let mut services = EvalServices::new(&NumericMode::Fast);
    let mut scratch = FunctionCallScratch::default();
    match invoke(target, &mut prepared, &mut services, &mut scratch) {
        Ok(v) => match v.as_number() { Some(x) => o(x), None => format!("E:{:?}", v).replace(' ', "_") },
        Err(f) => format!("E:{:?}", f).replace(' ', "_"),
    }
}
