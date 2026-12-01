#![allow(dead_code)]
mod f1_support;
use calc_func::value::CoreRef;
use f1_support::*;

#[test]
fn zz_scratch() {
    let Ok(path) = std::env::var("ROWS") else { return };
    for line in std::fs::read_to_string(path).unwrap().lines() {
        let mut it = line.split_whitespace();
        let Some(f) = it.next() else { continue };
        let args: Vec<_> = it.map(|h| n(f64::from_bits(u64::from_str_radix(h, 16).unwrap()))).collect();
        let r = match call(f, args) {
            Ok(v) => match v.core_ref() {
                CoreRef::Number(x) => format!("{:016x}", x.to_bits()),
                CoreRef::Error(e) => format!("{e:?}"),
                CoreRef::Text(t) => format!("T:{}", String::from_utf16_lossy(t.utf16_code_units())),
                _ => "other".into(),
            },
            Err(e) => format!("FAULT {e:?}").chars().take(60).collect(),
        };
        println!("OURS {line} => {r}");
    }
}
