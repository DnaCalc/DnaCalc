//! Scratch evaluator for lane lt2 (never committed). Reads lines `FUNC\targ\t...` from stdin;
//! arg is `n:HEX`, `c:HEX,HEX,...` (column), `r:HEX,...` (row), `t:text`, `b:0|1`, `e:#N/A`, `z`.
//! Prints one line per input: 16 hex digits, `E:<error>`, `T:<text>`, `B:<bool>` or `R:<fault>`.
#[path = "../tests/f1_support/mod.rs"]
mod f1_support;

use calc_func::value::{CoreValue, WorksheetErrorCode};
use f1_support::*;
use std::io::{BufRead, Write};

fn hex(h: &str) -> f64 {
    let h = h.trim_start_matches("0x");
    f64::from_bits(u64::from_str_radix(h, 16).expect("hex"))
}

fn main() {
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let mut out = std::io::BufWriter::new(stdout.lock());
    for line in stdin.lock().lines() {
        let line = line.unwrap();
        if line.is_empty() {
            continue;
        }
        let mut parts = line.split('\t');
        let func = parts.next().unwrap();
        let args: Vec<_> = parts
            .map(|a| {
                let (k, v) = a.split_once(':').unwrap_or((a, ""));
                match k {
                    "n" => n(hex(v)),
                    "c" => col(&v.split(',').map(hex).collect::<Vec<_>>()),
                    "r" => arr(vec![v.split(',').map(hex).collect()]),
                    "a" => arr(v.split('|').map(|row| row.split(',').map(hex).collect()).collect()),
                    "t" => t(v),
                    "ta" => arr_values(vec![v.split('\x1f').map(t).collect()]),
                    "b" => b(v == "1"),
                    "z" => missing(),
                    "e" => e(match v {
                        "#N/A" => WorksheetErrorCode::NA,
                        "#NUM!" => WorksheetErrorCode::Num,
                        "#VALUE!" => WorksheetErrorCode::Value,
                        "#DIV/0!" => WorksheetErrorCode::Div0,
                        _ => panic!("error {v}"),
                    }),
                    _ => panic!("arg kind {k}"),
                }
            })
            .collect();
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match func.strip_prefix("D:") {
            Some(name) => {
                let env = calc_func::locale::CalcEnvironment::dates(calc_func::locale::DateSystem::System1900);
                call_in(&env, None, None, name, args)
            }
            None => call(func, args),
        }));
        let s = match r {
            Err(_) => "R:panic".to_owned(),
            Ok(Err(fault)) => format!("R:{fault:?}").replace('\n', " "),
            Ok(Ok(v)) => match v.core() {
                CoreValue::Number(x) => format!("{:016x}", x.to_bits()),
                CoreValue::Error(code) => format!("E:{code:?}"),
                CoreValue::Text(t) => format!("T:{t:?}"),
                CoreValue::Logical(b) => format!("B:{b}"),
                other => format!("O:{other:?}").replace('\n', " "),
            },
        };
        writeln!(out, "{s}").unwrap();
    }
}
