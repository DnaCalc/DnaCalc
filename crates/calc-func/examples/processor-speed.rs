//! What one call of a function costs as Intel and as AMD, and this machine's own library function beside it
//! (docs/plan/MAC_PLAN.md, section 4). `cargo run --release -p calc-func --example processor-speed`, about 10 seconds.

use calc_func::value::{CalcValue, NumericMode};
use calc_func::{EvalServices, FunctionCallScratch, Notation, PreparedArguments, Processor};
use std::hint::black_box;
use std::time::Instant;

struct Given<'a>(&'a [f64]);

impl PreparedArguments for Given<'_> {
    fn count(&self) -> usize {
        self.0.len()
    }
    fn argument(&mut self, index: usize) -> CalcValue {
        CalcValue::number(self.0[index])
    }
}

const CALLS: u32 = 50_000;

/// Nanoseconds a call, the fastest of five rounds. The first argument changes with each call.
fn time(first: f64, mut call: impl FnMut(f64)) -> f64 {
    (0..5)
        .map(|_| {
            let start = Instant::now();
            for i in 0..CALLS {
                call(first + f64::from(i) * 1e-6);
            }
            start.elapsed().as_nanos() as f64 / f64::from(CALLS)
        })
        .fold(f64::INFINITY, f64::min)
}

fn main() {
    let ask = |name: &str, values: &[f64], mode: &NumericMode| {
        let target = calc_func::catalogue().resolve_surface(Notation::Call, name).unwrap();
        let mut values = values.to_vec();
        let mut scratch = FunctionCallScratch::new();
        time(values[0], |x| {
            values[0] = x;
            black_box(calc_func::invoke(target, &mut Given(&values), &mut EvalServices::new(mode), &mut scratch).unwrap());
        })
    };
    let intel = Processor::Intel.numeric_mode().unwrap();
    let amd = Processor::Amd.numeric_mode().unwrap();
    println!("{} {}, nanoseconds a call", std::env::consts::OS, std::env::consts::ARCH);
    println!("function\tintel\tamd\tlibrary alone");
    type Library = fn(f64) -> f64;
    let cases: [(&str, &[f64], Option<Library>); 11] = [
        ("ABS", &[1.1], Some(f64::abs)),
        ("LN", &[1.1], Some(f64::ln)),
        ("EXP", &[1.1], Some(f64::exp)),
        ("SIN", &[1.1], Some(f64::sin)),
        ("COS", &[1.1], Some(f64::cos)),
        ("TAN", &[1.1], Some(f64::tan)),
        ("ATAN", &[1.1], Some(f64::atan)),
        ("SUM", &[1.1, 2.2, 3.3], None),
        ("PMT", &[0.01, 360.0, 200_000.0], None),
        ("NORM.S.DIST", &[1.1, 1.0], None),
        ("BINOM.DIST", &[6.0, 10.0, 0.5, 0.0], None),
    ];
    for (name, values, library) in cases {
        let alone = library.map_or("-".to_string(), |f| {
            format!("{:.0}", time(values[0], |x| {
                black_box(f(black_box(x)));
            }))
        });
        println!("{name}\t{:.0}\t{:.0}\t{alone}", ask(name, values, &intel), ask(name, values, &amd));
    }
}
