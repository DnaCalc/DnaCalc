//! Intel FPATAN outside the first octant. A change must survive the
//! cut of the angle before the addition to pi or pi/2. On the table
//! path there is a second cut, before the addition to atan(j/32).
use super::*;

pub(crate) struct Quadrant {
    small: bool,
    table: [Big; 31],
}

// The final angle is positive. These are the two directed endpoints
// and the nearest of them. Compare at the actual quadrant's exponent.
fn images(x: Big) -> [Ext80; 3] {
    [crate::CW_RN, crate::CW_RD, crate::CW_RU].map(|cw| round_intel(false, x.e, x.m, false, cw))
}

impl Quadrant {
    pub(crate) fn new(small: bool) -> Self {
        let table = std::array::from_fn(|i| {
            let c = Big::from_u64(i as u64 + 2).scale2(-5);
            original_big_round_nearest(big_atan_unit(c), 67)
        });
        Self { small, table }
    }

    // The core angles are magnitudes. Choose a centre and sign only
    // after the correction can change the 67-bit angle. Swap and/or
    // reflect the solved ratio to realize a separating quadrant.
    fn finish(&self, t: Big, a: Big, b: Big, rng: &mut Rng) -> Option<Args> {
        let pi = original_big_round_nearest(Big::pi(), 67);
        let half = pi.scale2(-1);
        let mut try_pair = |j, neg, a: Big, b: Big| {
            let (a, b) = (cut(a), cut(b));
            if (a.e, a.m) == (b.e, b.m) {
                return None;
            }
            let negative = |mut x: crate::Ext80| {
                x.0[9] |= 128;
                x
            };
            for (base, add, swap) in [(half, false, true), (half, true, true), (pi, false, false)] {
                let image = |x: Big| images(base.add(if add { x } else { x.neg() }));
                if image(a) != image(b) {
                    let (n, d) = invert(Big { neg, ..t }, j, rng)?;
                    return Some(if !swap {
                        (n, negative(d))
                    } else if add {
                        (d, negative(n))
                    } else {
                        (d, n)
                    });
                }
            }
            None
        };
        if self.small {
            return try_pair(0, false, a, b);
        }
        for (i, &centre) in self.table.iter().enumerate() {
            for neg in [false, true] {
                let sum = |x| centre.add(Big { neg, ..cut(x) });
                if let Some(args) = try_pair(i as u64 + 2, neg, sum(a), sum(b)) {
                    return Some(args);
                }
            }
        }
        None
    }

    fn check(&self, t: Big, k: usize, rng: &mut Rng) -> Option<(Args, Change)> {
        let mut c = FPATAN_SMALL;
        let (group, c) = if self.small {
            ("FPATAN_SMALL", &mut c[..])
        } else {
            c[..4].copy_from_slice(&FPATAN_TABLE);
            ("FPATAN_TABLE", &mut c[..4])
        };
        let (z, _, _, _, g) = parts_with(t, c);
        let cube = cut(t.mul(z));
        let angle = |h| cut(t.sub(cut(cube.mul(rn(h)))));
        let a = angle(g);
        let saved = c[k];
        for delta in [-1, 1] {
            c[k] = next(saved, 67, delta > 0);
            let b = angle(parts_with(t, c).4);
            if a.m == b.m {
                continue;
            }
            if let Some(args) = self.finish(t, a, b, rng) {
                return Some((args, Change::Coefficient(group, k, delta)));
            }
        }
        None
    }

    pub(crate) fn draw(&self, rng: &mut Rng) -> Option<(Args, Change)> {
        let mut c = FPATAN_SMALL.map(abs);
        if !self.small {
            c[..4].copy_from_slice(&FPATAN_TABLE.map(abs));
            c[4..].fill(BIG_ZERO);
        }
        // Target the low bit at one of the cuts. The constant also
        // changes at crossings selected for the other even terms.
        let k = match (self.small, rng.below(256)) {
            (_, 0) => 1,
            (_, 1) => 2,
            (false, _) | (true, 2..=29) => 3,
            (true, 30..=35) => 4,
            _ => 5,
        };
        let t0 = Big {
            neg: false,
            e: if self.small { -5 } else { -7 },
            m: if self.small {
                ((0x8000_0000_0000_0000 | rng.word() >> 2) as u128) << 64
            } else {
                ((0xd000_0000_0000_0000 + rng.below(0x2e00_0000_0000_0000)) as u128) << 64
            },
        };
        let z0 = t0.mul(t0);
        let v0 = z0.mul(z0);
        let t = magnitude(t0);
        let z = magnitude(z0);
        let v = z * z;
        let unit = 2f64.powi(t0.e - 66);
        let h = |i: usize| c[i + 2].add(v0.mul(c[i + 4]));
        let outer = |i: usize| c[i].add(v0.mul(h(i)));
        let product = z0.mul(outer(1));
        let tail = t0.mul(z0).mul(outer(0).sub(product));
        let tail_phase = residue(tail, t0.e);

        // For c1 solve for a cut of z times the odd sum, in the
        // even sum's units. For c2 or c3 solve for the outer cut
        // (on the table path, c3 enters a nearest rounding instead).
        // For c4 or c5 first solve the inner midpoint B = b + v c,
        // v = t^4. Every step of B advances the outer phase by
        // (B/c + v) times the ratio of their units.
        let i = k % 2;
        let scale = |e| 2f64.powi(t0.e - e);
        let (error, speed, curvature) = if k == 1 {
            let speed = 2.
                * t
                * scale(c[0].e)
                * (magnitude(c[1]) + 3. * v * magnitude(c[3]) + 5. * v * v * magnitude(c[5]));
            (residue(product, c[0].e), speed, 0.5)
        } else if k <= 3 {
            let a = outer(i);
            let speed =
                4. * t * z * scale(a.e) * (magnitude(c[i + 2]) + 2. * v * magnitude(c[i + 4]));
            if !self.small && i == 1 {
                (phase(a), speed / 8., 1.5)
            } else {
                (residue(a, a.e), speed, 1.5)
            }
        } else {
            let b = h(i);
            (phase(b), 0.5 * t * z * scale(b.e) * magnitude(c[k]), 1.5)
        };
        let pi = original_big_round_nearest(Big::pi(), 67).m >> 61;
        let rate = z / (1. + z);
        let mut try_crossing = |linear: f64| {
            // Invert t^2 or t^4 to second order. Include the next
            // term of the fourth root for the longest jumps.
            let r = linear * unit / t;
            let d = linear * (1. - curvature * r + 3.5 * r * r);
            // d(t - atan(t))/dt = z/(1+z). Test the cubic residue
            // before reconstructing the stepped square and both cuts.
            let f = tail_phase + d * (rate + d * unit * t / (1. + z).powi(2));
            if (f - f.round()).abs() > 10. * z {
                return None;
            }
            if i == 1 && k >= 3 {
                let slope = 2.
                    * t
                    * scale(c[0].e)
                    * (magnitude(c[1]) + 3. * v * magnitude(c[3]) + 5. * v * v * magnitude(c[5]));
                let p = residue(product, c[0].e)
                    + d * (slope
                        + d * unit
                            * scale(c[0].e)
                            * (magnitude(c[1])
                                + 15. * v * magnitude(c[3])
                                + 45. * v * v * magnitude(c[5])));
                if (p - p.round()).abs() > 7. * z {
                    return None;
                }
            }
            // One copy of t is cut to 64 bits, so the smooth inverse
            // can land on the wrong side of a plateau.
            let m = (t0.m >> 61).checked_add_signed(d.round() as i128)?;
            let whole = ((tail.m >> (60 + t0.e - tail.e)) + 1) >> 1;
            let correction = whole as i128 + f.round() as i128;
            for m in m - 5..=m + 9 {
                if self.small {
                    // In quotient units the cut can give M or M-1.
                    // One must hit a directed or half-unit boundary
                    // after a quadrant adjustment. Here t has exponent
                    // -5, pi/2 +/- a has exponent 0 and pi - a has 1.
                    let a = m - correction as u128;
                    if ![a, a - 1].into_iter().any(|u| {
                        ((pi << 5) - u) % 128 == 0
                            || ((pi << 5) + u) % 128 == 0
                            || ((pi << 6) - u) % 256 == 0
                    }) {
                        continue;
                    }
                }
                if m < 1 << 66 || m >= 1 << 67 || self.small && m >= 3 << 65 {
                    continue;
                }
                if let Some(pair) = self.check(Big { m: m << 61, ..t0 }, k, rng) {
                    return Some(pair);
                }
            }
            None
        };
        if k >= 4 {
            let ratio = (magnitude(h(i)) / magnitude(c[k]) + v) * 2f64.powi(3 + h(i).e - c[i].e);
            let jumps = Phase {
                error: residue(outer(i), c[i].e) - error * ratio,
                speed: ratio,
                width: 9. * v,
            };
            jumps
                .offsets()
                .take(256)
                .find_map(|n| try_crossing((n as f64 - error) / speed))
        } else {
            // Between successive crossings the residue of the cubic
            // advances almost uniformly. Its curvature matters most
            // for the widely spaced midpoints of the table odd sum.
            let drift = (t / (1. + z).powi(2) - curvature * rate / t) * unit;
            Crossings::quadratic(error, speed, tail_phase, rate, drift, 10. * z)
                .find_map(|(linear, _)| try_crossing(linear))
        }
    }
}
