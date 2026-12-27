//! Seek consecutive Horner midpoints before recombining the sine
//! and cosine. The low bits of the centre are free to choose.
use super::*;
use original_cut67 as cut;
use original_near64 as rn;

fn magnitude_chain(c: &[Big], z: Big) -> [Big; 6] {
    let mut v = [BIG_ZERO; 6];
    let last = c.len() - 1;
    v[last] = Big {
        neg: false,
        ..c[last]
    };
    for i in (0..last).rev() {
        let h = if i + 1 == last {
            v[i + 1]
        } else {
            rn(v[i + 1])
        };
        v[i] = Big { neg: false, ..c[i] }.sub(cut(z.mul(h)));
    }
    v
}

fn reaches_outer(c: &[Big], z: Big, v: &[Big; 6], depth: usize) -> bool {
    let mut low = Big {
        m: v[depth].m >> 64 << 64,
        ..v[depth]
    };
    let mut high = next(low, 64, true);
    for a in c[..depth].iter().rev() {
        let add = |h| rn(Big { neg: false, ..*a }.sub(cut(z.mul(h))));
        low = add(low);
        high = add(high);
        if low.m == high.m {
            return false;
        }
    }
    true
}

// On the direct path the single instructions use two quadratics in
// the fourth power. Target a midpoint of one half and walk the inner
// sum against it. The paired instructions instead use the full chain.
fn split(rng: &mut Rng, sine: bool) -> Option<crate::Ext80> {
    let c = if sine { FPTAN_SMALL_G } else { FPTAN_SMALL_H };
    let i = rng.sign() as usize;
    let x = crate::ext(false, -3, rng.word() | 3 << 62);
    let at = |x: crate::Ext80| {
        let t = Big::from_unpacked(&unpack(&Ext80(x.0)));
        let z = cut(t.mul(t));
        let v = cut(z.mul(Big {
            m: z.m >> 64 << 64,
            ..z
        }));
        let h = c[i + 2].add(cut(v.mul(c[i + 4])));
        let g = c[i].add(cut(v.mul(rn(h))));
        (t, v, h, g)
    };
    let (t, v, h, g) = at(x);
    let rate = 4. * magnitude(t).powi(3);
    // The even cosine sum grows past 1/2. Its midpoint spacing
    // is twice the spacing of the leading coefficient.
    let speed = rate
        * (magnitude(c[i + 2]) + 2. * magnitude(v) * magnitude(c[i + 4]))
        * 2f64.powi(t.e - g.e);
    let inner = rate * magnitude(c[i + 4]) * 2f64.powi(t.e - h.e);
    for (d, _) in Crossings::new(phase(g), speed, phase(h), inner, 0.002 + inner) {
        let x = inputs::step(x, d.round() as i64);
        if crate::parts(&x).0 != 16380 {
            continue;
        }
        let (_, v, h, _) = at(x);
        let low = Big {
            m: h.m >> 64 << 64,
            ..h
        };
        let add = |u| rn(c[i].add(cut(v.mul(u)))).m;
        if add(low) != add(next(low, 64, true)) {
            return Some(x);
        }
    }
    None
}

pub(super) fn draw(rng: &mut Rng, name: &str, small: bool) -> Option<crate::Ext80> {
    if small && matches!(name, "FSIN" | "FCOS") {
        return split(rng, name == "FSIN");
    }
    let sine = rng.sign();
    let c: &[Big] = match (small, sine) {
        (false, false) => &FPTAN_TABLE_P,
        (false, true) => &FPTAN_TABLE_Q,
        (true, false) => &FPTAN_SMALL_H,
        (true, true) => &FPTAN_SMALL_G,
    };
    let e = if small { -3 } else { -5 };
    let step = if small { 1. } else { 16. };
    let mut sig = rng.word() | 1 << 63;
    if !small {
        sig = sig >> 4 << 4
    }
    let d = Big {
        neg: false,
        e,
        m: (sig as u128) << 64,
    };
    let z = cut(d.mul(d));
    let v = magnitude_chain(c, z);
    let mut speed = [0.; 5];
    let mut grad = 0.;
    for i in (0..c.len() - 1).rev() {
        grad = magnitude(v[i + 1]) - magnitude(z) * grad;
        speed[i] = -2. * magnitude(d) * grad * 2f64.powi(e - c[i].e);
    }
    // Successive inner crossings move the outer sum by nearly 30/8
    // or 42/16 of its own units. Solve for a whole period of drift
    // in a randomly chosen residue class of the inner crossing.
    let (p, q) = if sine { (21., 8) } else { (15., 4) };
    let ratio = speed[0] / speed[1];
    let drift = q as f64 * ratio - p;
    let first = rng.below(q) as f64 - phase(v[1]);
    let f = phase(v[0]) + first * ratio;
    let depth = if rng.below(4) == 0 { 1 } else { 2 };
    let offset = d.mul(z.mul(rn(v[0])));
    let residue = phase(Big {
        m: offset.m >> (e - offset.e),
        ..offset
    });
    let rate =
        magnitude(z) * (3. * magnitude(v[0]) + magnitude(d) * speed[0] * 2f64.powi(c[0].e - e));
    for n in 0..64 {
        let cycles = ((f.round() - f + n as f64) / drift).round();
        let delta = ((first + q as f64 * cycles) / (speed[1] * step)).round() * step;
        // The odd table term has to cross the midpoint of d - d³ Q.
        if !small && sine {
            let u = residue + delta * rate;
            if (u - u.round()).abs() > 0.002 {
                continue;
            }
        }
        if depth == 2 {
            let u = phase(v[2]) + delta * speed[2];
            if (u - u.round()).abs() > 0.003 {
                continue;
            }
        }
        let Some(m) = sig.checked_add_signed(delta as i64) else {
            continue;
        };
        if m >> 63 == 0 {
            continue;
        }
        let d = Big {
            m: (m as u128) << 64,
            ..d
        };
        let z = cut(d.mul(d));
        let v = magnitude_chain(c, z);
        if !reaches_outer(c, z, &v, depth) {
            continue;
        }
        if small {
            return Some(crate::ext(rng.sign(), e, m));
        }
        let low = Big {
            m: v[0].m >> 64 << 64,
            ..v[0]
        };
        let correction = |g| {
            if sine {
                rn(d.sub(cut(d.mul(cut(z.mul(g)))))).m
            } else {
                rn(z.mul(g)).m
            }
        };
        if correction(low) == correction(next(low, 64, true)) {
            continue;
        }
        let centre = Big::from_u64(9 + 2 * rng.below(2)).scale2(-4);
        let x = centre.add(Big {
            neg: rng.sign(),
            ..d
        });
        return Some(crate::Ext80(x.to_ext(crate::CW_RN).0));
    }
    None
}
