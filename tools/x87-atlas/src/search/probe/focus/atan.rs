//! Work in the quotient's 67-bit units. Only construct y and x once
//! two neighbouring correction values could straddle the last cut.
use super::*;
use original_cut67 as cut;
use original_near64 as rn;

fn abs(t: Big) -> Big {
    Big { neg: false, ..t }
}
fn residue(v: Big, e: i32) -> f64 {
    let m = (v.m >> (e - v.e)) as u64;
    (m.wrapping_shl(3) as i64) as f64 * 2f64.powi(-64)
}

// Invert t = (y-cx)/(x+cy). Vary the denominator to get a
// representable numerator and verify the rounded quotient itself.
fn invert(t: Big, j: u64, rng: &mut Rng) -> Option<Args> {
    let c = Big::from_u64(j).scale2(-5);
    let one = Big::from_u64(1);
    let ratio = if j == 0 {
        t
    } else {
        c.add(t).div(one.sub(c.mul(t)))
    };
    if j != 0 && (magnitude(ratio) > 1. || (magnitude(ratio) - j as f64 / 32.).abs() >= 1. / 64.) {
        return None;
    }
    for _ in 0..if j == 0 { 24 } else { 64 } {
        let x = crate::ext(false, 0, rng.word() | 1 << 63);
        let b = Big::from_unpacked(&unpack(&Ext80(x.0)));
        let guess = crate::Ext80(ratio.mul(b).to_ext(crate::CW_RN).0);
        for y in [guess, inputs::step(guess, 1)] {
            let a = Big::from_unpacked(&unpack(&Ext80(y.0)));
            let u = if j == 0 {
                cut(a.div(b))
            } else {
                cut(a.sub(c.mul(b)).div(cut(b.add(c.mul(a)))))
            };
            if (u.e, u.m, u.neg) == (t.e, t.m, t.neg) {
                return Some((y, x));
            }
        }
    }
    None
}

fn parts(t: Big, c: &[Big]) -> (Big, Big, Big, Big, Big) {
    let z = rn(t.mul(Big {
        m: t.m >> 64 << 64,
        ..t
    }));
    let v = if c.len() == 4 {
        cut(z.mul(z))
    } else {
        rn(z.mul(z))
    };
    let half = |i: usize| {
        let h = if c.len() == 6 {
            rn(abs(c[i + 2]).add(cut(v.mul(abs(c[i + 4])))))
        } else {
            abs(c[i + 2])
        };
        abs(c[i]).add(cut(v.mul(h)))
    };
    let even = half(0);
    let odd = half(1);
    let product = z.mul(if c.len() == 4 { rn(odd) } else { cut(odd) });
    let g = cut(even).sub(cut(product));
    (z, even, odd, product, g)
}

pub(super) fn draw(rng: &mut Rng, small: bool) -> Option<Args> {
    let c: &[Big] = if small { &FPATAN_SMALL } else { &FPATAN_TABLE };
    let t0 = Big {
        neg: false,
        e: if small { -5 } else { -7 },
        m: (1 << 127) | ((rng.word() as u128) << if small { 62 } else { 63 }),
    };
    let t = magnitude(t0);
    if !small && t > 0.01557 {
        return None;
    }
    let (z0, even, odd, product, g) = parts(t0, c);
    let z = magnitude(z0);
    let scale = 2f64.powi(t0.e - c[0].e);
    let which = rng.below(3);
    // Either a cut within one half or the point where z times the
    // odd half changes the low bit of the combined significand.
    let (error, slope) = match which {
        0 => (residue(even, c[0].e), 4. * t * z * magnitude(c[2]) * scale),
        1 => (
            residue(product, c[0].e),
            2. * t * (magnitude(c[1]) + 3. * z * z * magnitude(c[3])) * scale,
        ),
        // Each quotient step is one eighth of a 64-bit unit.
        _ if !small => (phase(odd), t * z * magnitude(c[3]) * scale),
        _ => (residue(odd, c[1].e), 8. * t * z * magnitude(c[3]) * scale),
    };
    let tail = t0.mul(z0).mul(rn(g));
    let rate = z * (3. * magnitude(c[0]) - 5. * z * magnitude(c[1]) + 7. * z * z * magnitude(c[2]));
    let width = rate * 0.75 + t * z / scale * 1.35 + 0.00005;
    let offset = if which == 0 && rng.sign() {
        (rng.below(201) as f64 - 100.) * 0.005 * z * z
    } else {
        0.
    };
    for (delta, _) in Crossings::new(error + offset, slope, residue(tail, t0.e), rate, width) {
        let Some(m) = (t0.m >> 61).checked_add_signed(delta.round() as i128) else {
            continue;
        };
        if m < 1 << 66 || m >= 1 << 67 || small && m >= 3 << 65 {
            continue;
        }
        let t = Big { m: m << 61, ..t0 };
        let (z, even, odd, p, g) = parts(t, c);
        let other = match which {
            0 => next(cut(even), 67, residue(even, c[0].e) < 0.).sub(cut(p)),
            1 => {
                let unit = 1u128 << (61 + c[0].e - p.e);
                let m = if residue(p, c[0].e) < 0. {
                    (p.m | (unit - 1)).checked_add(1)?
                } else {
                    (p.m & !(unit - 1)).checked_sub(1 << 61)?
                };
                if m < 1 << 127 {
                    continue;
                }
                cut(even).sub(Big { m, ..p })
            }
            _ if !small => {
                let rounded = rn(odd);
                let other = next(rounded, 64, rounded.m <= odd.m);
                cut(even).sub(cut(z.mul(other)))
            }
            _ => cut(even).sub(cut(z.mul(next(cut(odd), 67, residue(odd, c[1].e) < 0.)))),
        };
        if rn(g).m == rn(other).m {
            continue;
        }
        let angle = |v| t.sub(cut(cut(t.mul(z)).mul(rn(v))));
        let (a, b) = (angle(g), angle(other));
        if small {
            // Half units include both directed and nearest boundaries.
            if (a.m >> 63, a.m << 65 == 0) == (b.m >> 63, b.m << 65 == 0) {
                continue;
            }
            if let Some(pair) = invert(t, 0, rng) {
                return Some(pair);
            }
        } else if cut(a).m != cut(b).m {
            // Prefer a small table contribution. Vary centre and side
            // because the final addition can still absorb the change.
            for j in 2..=32 {
                let centre = Big::from_u64(j).scale2(-5);
                let table = original_big_round_nearest(big_atan_unit(centre), 67);
                for neg in [false, true] {
                    let sum = |v| {
                        let a = table.add(Big { neg, ..cut(v) });
                        (a.m >> 63, a.m << 65 == 0)
                    };
                    if sum(a) != sum(b)
                        && let Some(pair) = invert(Big { neg, ..t }, j, rng)
                    {
                        return Some(pair);
                    }
                }
            }
        }
    }
    None
}
