//! Logarithm crossings. The final multiplier is free. The caller
//! chooses y after checking whether a change survives into the log.
use super::*;
use original_cut67 as cut;
use original_near64 as rn;

fn big(x: crate::Ext80) -> Big {
    Big::from_unpacked(&unpack(&Ext80(x.0)))
}
fn ext(x: Big) -> crate::Ext80 {
    crate::Ext80(x.to_ext(crate::CW_RN).0)
}
fn neighbours(x: Big) -> [Big; 2] {
    let low = Big {
        m: x.m >> 64 << 64,
        ..x
    };
    [low, next(low, 64, true)]
}

// Each half is a quadratic in v = s^4. Walk successive outer
// midpoints. Check whether flipping the inner sum would propagate
// through the outer sum, the combination of halves and the final cut.
pub(super) fn near(rng: &mut Rng, plus: bool) -> Option<crate::Ext80> {
    let one = Big::from_u64(1);
    let two = one.scale2(1);
    let i = rng.sign() as usize;
    let c = FYL2X_INTEL_NEAR_ONE;
    let f = crate::ext(rng.below(4) != 0, -4, rng.word() | 7 << 61);
    let x = if plus { f } else { ext(one.add(big(f))) };
    let parts = |x: crate::Ext80| {
        let x = big(x);
        let f = if plus { x } else { x.sub(one) };
        let d = if plus {
            cut(big_add_exact(two, f).0)
        } else {
            x.add(one)
        };
        let a = cut(f.mul(LOG2E_NEAR67));
        let s = cut(a.sub(a.mul(d.sub(two).div(d))));
        let w = rn(s.mul(Big {
            m: s.m >> 64 << 64,
            ..s
        }));
        let v = cut(w.mul(w));
        let inner = c[i + 2].add(cut(v.mul(c[i + 4])));
        let g = c[i].add(cut(v.mul(rn(inner))));
        (s, w, v, inner, g)
    };
    let (s, _, v, inner, g) = parts(x);
    let f = if plus { big(x) } else { big(x).sub(one) };
    let den = 1. + if f.neg { -0.5 } else { 0.5 } * magnitude(f);
    let slope = 4. * magnitude(s).powi(3) * magnitude(LOG2E_NEAR67) / (den * den);
    let dz = if !plus && f.neg { -slope } else { slope };
    let speed = dz
        * (magnitude(c[i + 2]) + 2. * magnitude(v) * magnitude(c[i + 4]))
        * 2f64.powi(big(x).e - c[i].e);
    let rate = dz * magnitude(c[i + 4]) * 2f64.powi(big(x).e - c[i + 2].e);
    // A small fraction of attempts also test the outer midpoint
    // irrespective of the next coefficient's phase.
    if rng.below(64) == 0 {
        return Some(inputs::step(x, (-phase(g) / speed).round() as i64));
    }
    let width = 0.0015 + rate.abs();
    for (d, _) in Crossings::new(phase(g), speed, phase(inner), rate, width) {
        let x = inputs::step(x, d.round() as i64);
        let (s, w, v, inner, _) = parts(x);
        let [a, b] = neighbours(inner).map(|p| rn(c[i].add(cut(v.mul(p)))));
        if a.m == b.m {
            continue;
        }
        let other = intel_poly(v, &[c[1 - i], c[3 - i], c[5 - i]]);
        let final_cut = |p| {
            let (even, odd) = if i == 0 { (p, other) } else { (other, p) };
            let q = rn(cut(w.mul(even)).add(cut(v.mul(odd))));
            cut(s.add(s.mul(q))).m
        };
        if final_cut(a) != final_cut(b) {
            return Some(x);
        }
    }
    None
}

// Solve for G = a + w RN64(b + wc) near a midpoint while z w G is
// close to a multiple of the unit of cut67(2 log2(e) z). Here w=z².
// The second condition is independent of the last three bits of s.
pub(super) fn table(rng: &mut Rng, plus: bool) -> Option<crate::Ext80> {
    let [a, b, c] = FYL2X_INTEL_TABLE;
    let one = Big::from_u64(1);
    let j = 4 + rng.below(5);
    let centre = Big::from_u64(2 * j + 65).scale2(-6);
    let tail = (rng.word() >> 8) + if rng.sign() { 3 << 56 } else { 0 };
    let m = crate::ext(false, 0, (1 << 63) | (j << 58) | tail);
    let x = if plus { ext(big(m).sub(one)) } else { m };
    let parts = |x: crate::Ext80| {
        let m = if plus { cut(one.add(big(x))) } else { big(x) };
        let z = rn(m.sub(centre).div(rn(m.add(centre))));
        let s = cut(z.mul(LOG2E_NEAR67).scale2(1));
        let w = cut(z.mul(z));
        let inner = b.add(cut(w.mul(c)));
        let g = a.add(cut(w.mul(rn(inner))));
        (z, s, w, g)
    };
    let (z, s, w, g) = parts(x);
    let k = cut(z.mul(cut(w.mul(rn(g)))));
    let gap = 61 + (s.e - k.e);
    let residue = (k.m << (128 - gap)) as i128 as f64 * 2f64.powi(-128);
    let e = big(x).e;
    let (z, w) = (
        if z.neg { -magnitude(z) } else { magnitude(z) },
        magnitude(w),
    );
    let slope = 0.5 * (1. - w) / magnitude(big(m)) * 2f64.powi(e);
    let speed = 4. * z * slope * (magnitude(b) + 2. * w * magnitude(c));
    let rate = z.signum()
        * slope
        * w
        * (3. * magnitude(a) + 5. * w * magnitude(b) + 7. * w * w * magnitude(c))
        * 2f64.powi(3 - s.e);
    // Keep room for the first rounding of m + centre.
    let margin = 0.00025 + rate.abs() * z.abs() * 2f64.powi(-e) * 1.15;
    for (d, p) in Crossings::new(phase(g), speed, residue, rate, 0.51 * rate.abs() + margin) {
        let step = d.round();
        if (step - d).abs() * speed.abs() > w * 3. + 0.000015
            || (p + (step - d) * rate).abs() > margin
        {
            continue;
        }
        let x = inputs::step(x, step as i64);
        let (z, s, w, g) = parts(x);
        let [lo, hi] = neighbours(g).map(|v| rn(s.add(cut(z.mul(cut(w.mul(v)))))));
        if lo.m != hi.m {
            return Some(x);
        }
    }
    None
}
