//! A trial, not part of DNA Calc: `apply.py` puts this file into a copy of calc-func. Every step is rounded once, to 64
//! bits, and the system's mathematics library answers in the place of the x87 instructions. On a Mac that is how Excel for
//! Mac 16.118.1 was seen to calculate (`../APPLE-LIBRARY.md`).

use super::soft87::{self, Ext80, ext_from_f64 as wide, ext_lg2, ext_ln2, ext_one};
use super::{CW, Fpu};

pub(crate) struct Single;

fn narrow(x: &Ext80) -> f64 {
    soft87::ext_to_f64(x, CW)
}

pub(crate) fn exp(x: &Ext80) -> Ext80 {
    wide(narrow(x).exp())
}

impl Fpu for Single {
    fn add(a: &Ext80, b: &Ext80, _: u16) -> Ext80 { wide(narrow(a) + narrow(b)) }
    fn sub(a: &Ext80, b: &Ext80, _: u16) -> Ext80 { wide(narrow(a) - narrow(b)) }
    fn mul(a: &Ext80, b: &Ext80, _: u16) -> Ext80 { wide(narrow(a) * narrow(b)) }
    fn div(a: &Ext80, b: &Ext80, _: u16) -> Ext80 { wide(narrow(a) / narrow(b)) }
    fn sqrt(x: &Ext80, _: u16) -> Ext80 { wide(narrow(x).sqrt()) }
    fn rndint(x: &Ext80, cw: u16) -> Ext80 { wide(narrow(&soft87::ext_rndint(x, cw))) }
    fn scale(x: &Ext80, k: &Ext80, cw: u16) -> Ext80 { wide(narrow(&soft87::ext_scale(x, k, cw))) }
    // Sines, cosines and tangents are whole functions of the library (`apply.py`), and so is the exponential.
    fn prem1_quo(_: &Ext80, _: &Ext80, _: u16) -> (Ext80, u8) { unreachable!("a reduction by pi") }
    fn f2xm1(_: &Ext80, _: u16) -> Ext80 { unreachable!("a power of two") }
    fn tan(_: &Ext80, _: u16) -> Ext80 { unreachable!("a tangent") }
    fn fyl2x(y: &Ext80, x: &Ext80, _: u16) -> Ext80 {
        let x = narrow(x);
        wide(if y.0 == ext_ln2().0 {
            x.ln()
        } else if y.0 == ext_lg2().0 {
            x.log10()
        } else {
            narrow(y) * x.log2()
        })
    }
    fn fpatan(y: &Ext80, x: &Ext80, _: u16) -> Ext80 {
        wide(if x.0 == ext_one().0 { narrow(y).atan() } else { narrow(y).atan2(narrow(x)) })
    }
    fn store(x: &Ext80, _: u16) -> f64 { narrow(x) }
}
