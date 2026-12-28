//! What a trendline is fitted to: its coefficients, the curve, R² and the equation beside the line (dc-zjsg.6, dc-3zb90).
use calc_value::SameBits as _;
use calc_doc_model::ChartTrendline;

/// A trendline fitted to its points. A moving average is not one of these.
#[derive(Clone, Debug, PartialEq)]
pub struct Fitted {
    kind: Kind,
    /// From the constant up. For `Exp` and `Power` the constant is the logarithm of the factor.
    pub coefficients: Vec<f64>,
    pub r_squared: f64,
    /// The constant was held, so an equation through 0 leaves it out.
    held: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Poly,
    Exp,
    Log,
    Power,
}

/// Least squares of `ys` on the powers of `xs`, with a constant unless one is held.
fn least_squares(xs: &[f64], ys: &[f64], degree: usize, held: Option<f64>) -> Option<Vec<f64>> {
    let first = usize::from(held.is_some());
    if xs.len() < degree + 1 - first {
        return None;
    }
    let size = degree + 1 - first;
    let mut a = vec![vec![0.0f64; size + 1]; size];
    for (&x, &y) in xs.iter().zip(ys) {
        let y = y - held.unwrap_or(0.0);
        let powers: Vec<f64> = (first..=degree).map(|k| x.whole_power(k as i32)).collect();
        for r in 0..size {
            for c in 0..size {
                a[r][c] += powers[r] * powers[c];
            }
            a[r][size] += powers[r] * y;
        }
    }
    // Gaussian elimination with partial pivoting.
    for col in 0..size {
        let pivot = (col..size).max_by(|&i, &j| a[i][col].abs().total_cmp(&a[j][col].abs()))?;
        if a[pivot][col].abs() < 1e-300 {
            return None;
        }
        a.swap(col, pivot);
        for row in 0..size {
            if row != col {
                let f = a[row][col] / a[col][col];
                for k in col..=size {
                    a[row][k] -= f * a[col][k];
                }
            }
        }
    }
    let mut out: Vec<f64> = (0..size).map(|i| a[i][size] / a[i][i]).collect();
    if let Some(held) = held {
        out.insert(0, held);
    }
    Some(out)
}

/// A number of the text beside a trendline: five digits and at most four decimals; a very small or large one is `2E-05`.
fn figure(value: f64) -> String {
    if value == 0.0 {
        return "0".into();
    }
    let size = libm::log10(value.abs()).floor() as i32;
    if !(-4..=5).contains(&size) {
        let text = format!("{value:.0E}");
        let (digits, power) = text.split_once('E').unwrap_or((&text, "0"));
        let power: i32 = power.parse().unwrap_or(0);
        return format!("{digits}E{}{:02}", if power < 0 { '-' } else { '+' }, power.abs());
    }
    let text = format!("{value:.*}", (4 - size).clamp(0, 4) as usize);
    let text = if text.contains('.') { text.trim_end_matches('0').trim_end_matches('.') } else { &text };
    if text == "-0" { "0".into() } else { text.to_owned() }
}

impl Fitted {
    /// `None` for a moving average, for too few points, and for numbers the kind cannot take.
    pub fn new(line: &ChartTrendline, points: &[(f64, f64)]) -> Option<Self> {
        let held = line.intercept.as_deref().and_then(|v| v.trim().parse::<f64>().ok()).filter(|v| v.is_finite());
        let (xs, ys): (Vec<f64>, Vec<f64>) = points.iter().copied().filter(|(x, y)| x.is_finite() && y.is_finite()).unzip();
        let logs = |values: &[f64]| values.iter().map(|v| (*v > 0.0).then(|| libm::log(*v))).collect::<Option<Vec<f64>>>();
        let (kind, degree, xs, ys, held) = match line.kind.as_str() {
            "linear" | "" => (Kind::Poly, 1, xs, ys, held),
            "poly" => (Kind::Poly, line.order.unwrap_or(2).clamp(2, 6) as usize, xs, ys, held),
            "exp" => (Kind::Exp, 1, xs, logs(&ys)?, held.filter(|h| *h > 0.0).map(libm::log)),
            "log" => (Kind::Log, 1, logs(&xs)?, ys, None),
            "power" => (Kind::Power, 1, logs(&xs)?, logs(&ys)?, None),
            _ => return None,
        };
        let coefficients = least_squares(&xs, &ys, degree, held)?;
        let mean = if held.is_some() { 0.0 } else { ys.iter().sum::<f64>() / ys.len() as f64 };
        let of = |x: f64| coefficients.iter().rev().fold(0.0, |sum, c| sum * x + c);
        let (left, whole) = xs.iter().zip(&ys).fold((0.0, 0.0), |(left, whole), (x, y)| (left + (y - of(*x)).whole_power(2), whole + (y - mean).whole_power(2)));
        let r_squared = if whole == 0.0 { 1.0 } else { 1.0 - left / whole };
        Some(Self { kind, coefficients, r_squared, held: held.is_some() })
    }

    pub fn at(&self, x: f64) -> f64 {
        let of = |x: f64| self.coefficients.iter().enumerate().map(|(k, c)| c * x.whole_power(k as i32)).sum::<f64>();
        match self.kind {
            Kind::Poly => of(x),
            Kind::Exp => libm::exp(of(x)),
            Kind::Log => of(libm::log(x)),
            Kind::Power => libm::exp(of(libm::log(x))),
        }
    }

    /// Whether the curve is a straight line.
    pub fn straight(&self) -> bool {
        self.kind == Kind::Poly && self.coefficients.len() == 2
    }

    /// Whether it has values for positive x only.
    pub fn above_zero(&self) -> bool {
        matches!(self.kind, Kind::Log | Kind::Power)
    }

    /// The equation, in pieces with whether they stand raised.
    fn equation(&self, figure: &dyn Fn(f64) -> String) -> Vec<(String, bool)> {
        let mut pieces = vec![("y = ".to_owned(), false)];
        let factor = |c: f64| match figure(c.abs()).as_str() {
            "1" => String::new(),
            text => text.to_owned(),
        };
        let own = |c: f64| if c < 0.0 { "-" } else { "" };
        let c = &self.coefficients;
        match self.kind {
            Kind::Exp => {
                pieces.push((format!("{}e", factor(libm::exp(c[0]))), false));
                pieces.push((format!("{}{}x", own(c[1]), factor(c[1])), true));
            }
            Kind::Power => {
                pieces.push((format!("{}x", factor(libm::exp(c[0]))), false));
                pieces.push((figure(c[1]), true));
            }
            Kind::Poly | Kind::Log => {
                for (power, value) in c.iter().enumerate().rev() {
                    let text = figure(value.abs());
                    // A term that is nothing at all is left out, but not the first one.
                    if power == 0 && (text == "0" && c.len() > 1 || self.held && *value == 0.0) || *value == 0.0 && (1..c.len() - 1).contains(&power) {
                        continue;
                    }
                    let sign = if power == c.len() - 1 { own(*value) } else if *value < 0.0 { " - " } else { " + " };
                    let name = if self.kind == Kind::Log { "ln(x)" } else { "x" };
                    pieces.push((format!("{sign}{}", if power == 0 { text } else { format!("{}{name}", factor(*value)) }), false));
                    if power > 1 {
                        pieces.push((power.to_string(), true));
                    }
                }
            }
        }
        pieces
    }

    /// The lines of the text beside the trendline, in pieces with whether they stand raised.
    pub fn label(&self, line: &ChartTrendline, profile: &calc_fml::FormatProfile, dates: calc_func::locale::DateSystem) -> Vec<Vec<(String, bool)>> {
        let figure = |value: f64| line.label_format.as_deref()
            .and_then(|code| calc_func::cell_text(profile, dates, &calc_value::CalcValue::number(value), code).ok())
            .unwrap_or_else(|| figure(value));
        let mut lines = Vec::new();
        if line.shows_equation {
            lines.push(self.equation(&figure));
        }
        if line.shows_r_squared {
            lines.push(vec![(format!("R² = {}", figure(self.r_squared)), false)]);
        }
        lines
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(kind: &str, order: Option<u32>, intercept: Option<&str>, points: &[(f64, f64)]) -> String {
        let line = ChartTrendline {
            kind: kind.into(), order, intercept: intercept.map(str::to_owned), shows_equation: true, shows_r_squared: true, ..Default::default()
        };
        let lines = Fitted::new(&line, points).unwrap().label(&line, &calc_fml::FormatProfile::for_culture("en-US").unwrap(), calc_fml::DateSystem::System1900);
        lines.iter().map(|line| line.iter().map(|(text, raised)| if *raised { format!("^{text}") } else { text.clone() }).collect::<String>())
            .collect::<Vec<_>>().join("|")
    }

    #[test]
    fn dc_3zb90__a_trendline_says_its_equation() {
        let points = [(1., 3.), (2., 1.), (3., 8.), (4., 5.), (5., 2.)];
        assert_eq!(said("linear", None, None, &points), "y = 0.2x + 3.2|R² = 0.013");
        assert_eq!(said("linear", None, Some("0"), &points), "y = 1.0727x|R² = 0.6145");
        assert_eq!(said("poly", Some(2), None, &[(1., 1.), (2., 4.), (3., 9.), (4., 16.)]), "y = x^2|R² = 1");
        assert_eq!(said("exp", None, None, &[(0., 2.), (1., 4.), (2., 8.)]), "y = 2e^0.6931x|R² = 1");
        assert_eq!(said("power", None, None, &[(1., 3.), (2., 12.), (4., 48.)]), "y = 3x^2|R² = 1");
        assert_eq!(said("linear", None, None, &[(0., 0.), (1., -0.00002)]), "y = -2E-05x|R² = 1");
    }
}
