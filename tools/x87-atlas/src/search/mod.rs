//! Differential operand selection for the x87 value models.
mod probe;

use crate::{CW_RD, CW_RN, CW_RU, CW_RZ, Ext80, Model, model, soft87};
use probe::{Change, Trace};

const MODES: [u16; 4] = [CW_RN, CW_RD, CW_RU, CW_RZ];
const NAMES: [&str; 8] = [
    "F2XM1", "FYL2X", "FPTAN", "FPATAN", "FYL2XP1", "FSIN", "FCOS", "FSINCOS",
];
type Args = (Ext80, Ext80);
type Answer = [[u8; 10]; 2];

#[derive(Clone, Copy)]
struct Op {
    name: &'static str,
    amd: bool,
}

impl Op {
    fn original(self, (y, x): Args, cw: u16) -> Answer {
        if self.name == "FSINCOS" {
            let (s, c) = soft87::intel::ext_sincos(&x, cw);
            return [s.0, c.0];
        }
        let m = if self.amd { Model::Amd } else { Model::Intel };
        let v = if self.name == "FYL2XP1" {
            soft87::intel::ext_fyl2xp1(&y, &x, cw)
        } else {
            model(m, self.name, &y, &x, cw).unwrap()
        };
        [v.0, [0; 10]]
    }
}

// The standalone atlas runs tests via the selftest command. Its path
// imports have workspace-only test dependencies under cfg(test).
pub fn selftest() {
    for amd in [false, true] {
        for &name in &NAMES[..if amd { 4 } else { 8 }] {
            let op = Op { name, amd };
            let mut trace = Trace::default();
            let mut sensitive = false;
            let mut coefficient = false;
            for i in 1..128 {
                let x = soft87::ext_from_f64(i as f64 / 128.);
                let y = if name == "FPATAN" {
                    soft87::ext_from_f64(0.03125)
                } else {
                    soft87::ext_ln2()
                };
                for cw in MODES {
                    let z = probe::evaluate(op, (y, x), cw, Change::None, Some(&mut trace));
                    assert_eq!(z.bits.value, op.original((y, x), cw));
                    if !coefficient {
                        for &(group, _) in &trace.groups {
                            let fault = Change::Coefficient(group, 0, 1 << 40);
                            let v = probe::evaluate(op, (y, x), cw, fault, None);
                            coefficient |= v.bits.value != z.bits.value;
                        }
                    }
                    if !sensitive {
                        for (idx, step) in trace.steps.iter().enumerate() {
                            if step.m == 0 {
                                continue;
                            }
                            let v = probe::evaluate(op, (y, x), cw, Change::Flip(idx), None);
                            sensitive |= v.bits.value != z.bits.value;
                        }
                    }
                }
            }
            assert!(sensitive && coefficient, "{name} amd={amd}");
        }
    }
}
