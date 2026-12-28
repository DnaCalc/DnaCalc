//! Whether a loop feeds a change or works against it, read from the formulas at the values they have now. A change
//! that comes back in its own direction feeds itself (reinforcing); one that comes back the other way is worked
//! against (balancing). Only the direction is told: every number the view shows comes from the engine.

/// A value with how it changes when the watched name changes.
#[derive(Clone, Copy, Debug)]
struct Slope {
    value: f64,
    change: f64,
}

struct Reader<'a> {
    rest: &'a str,
    watched: &'a str,
    values: &'a dyn Fn(&str) -> Option<f64>,
}

/// How this formula moves when `watched` goes up a little: up, down or not at all. `None` when it has something
/// this doesn't read, such as a lookup or a range.
pub(super) fn direction(formula: &str, watched: &str, values: &dyn Fn(&str) -> Option<f64>) -> Option<std::cmp::Ordering> {
    let mut reader = Reader { rest: formula.trim().strip_prefix('=')?, watched, values };
    let slope = reader.sum()?;
    (reader.next() == None && slope.change.is_finite()).then(|| slope.change.partial_cmp(&0.0)).flatten()
}

impl Reader<'_> {
    fn next(&mut self) -> Option<char> {
        self.rest = self.rest.trim_start();
        self.rest.chars().next()
    }

    fn take(&mut self, wanted: char) -> bool {
        let found = self.next() == Some(wanted);
        if found {
            self.rest = &self.rest[wanted.len_utf8()..];
        }
        found
    }

    fn sum(&mut self) -> Option<Slope> {
        let mut left = self.product()?;
        loop {
            let sign = if self.take('+') { 1.0 } else if self.take('-') { -1.0 } else { return Some(left) };
            let right = self.product()?;
            left = Slope { value: left.value + sign * right.value, change: left.change + sign * right.change };
        }
    }

    fn product(&mut self) -> Option<Slope> {
        let mut left = self.power()?;
        loop {
            if self.take('*') {
                let right = self.power()?;
                left = Slope { value: left.value * right.value, change: left.change * right.value + left.value * right.change };
            } else if self.take('/') {
                let right = self.power()?;
                left = Slope {
                    value: left.value / right.value,
                    change: (left.change * right.value - left.value * right.change) / (right.value * right.value),
                };
            } else {
                return Some(left);
            }
        }
    }

    fn power(&mut self) -> Option<Slope> {
        let mut left = self.sign()?;
        while self.take('^') {
            let right = self.sign()?;
            if right.change != 0.0 {
                return None;
            }
            left = Slope { value: left.value.powf(right.value), change: right.value * left.value.powf(right.value - 1.0) * left.change };
        }
        Some(left)
    }

    fn sign(&mut self) -> Option<Slope> {
        if self.take('-') {
            let held = self.sign()?;
            return Some(Slope { value: -held.value, change: -held.change });
        }
        if self.take('+') {
            return self.sign();
        }
        let mut held = self.part()?;
        while self.take('%') {
            held = Slope { value: held.value / 100.0, change: held.change / 100.0 };
        }
        Some(held)
    }

    fn part(&mut self) -> Option<Slope> {
        if self.take('(') {
            let held = self.sum()?;
            return self.take(')').then_some(held);
        }
        let first = self.next()?;
        if first.is_ascii_digit() || first == '.' {
            let end = self.rest.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(self.rest.len());
            let value = self.rest[..end].parse().ok()?;
            self.rest = &self.rest[end..];
            return Some(Slope { value, change: 0.0 });
        }
        if !first.is_alphabetic() && first != '_' {
            return None;
        }
        let end = self.rest.find(|c: char| !c.is_alphanumeric() && !matches!(c, '_' | '.')).unwrap_or(self.rest.len());
        let (word, rest) = self.rest.split_at(end);
        self.rest = rest;
        if self.take('(') {
            return self.call(word);
        }
        Some(Slope { value: (self.values)(word)?, change: f64::from(u8::from(word.eq_ignore_ascii_case(self.watched))) })
    }

    fn call(&mut self, name: &str) -> Option<Slope> {
        let mut given = vec![self.sum()?];
        while self.take(',') {
            given.push(self.sum()?);
        }
        if !self.take(')') {
            return None;
        }
        let one = given[0];
        let total = || Slope { value: given.iter().map(|held| held.value).sum(), change: given.iter().map(|held| held.change).sum() };
        Some(match (name.to_ascii_uppercase().as_str(), given.len()) {
            ("MAX", _) => given.iter().copied().reduce(|a, b| if b.value > a.value { b } else { a })?,
            ("MIN", _) => given.iter().copied().reduce(|a, b| if b.value < a.value { b } else { a })?,
            ("SUM", _) => total(),
            ("AVERAGE", count) => Slope { value: total().value / count as f64, change: total().change / count as f64 },
            ("ABS", 1) => Slope { value: one.value.abs(), change: one.change * one.value.signum() },
            ("SQRT", 1) => Slope { value: one.value.sqrt(), change: one.change / (2.0 * one.value.sqrt()) },
            ("EXP", 1) => Slope { value: one.value.exp(), change: one.change * one.value.exp() },
            ("LN", 1) => Slope { value: one.value.ln(), change: one.change / one.value },
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cmp::Ordering::{Equal, Greater, Less};

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn the_direction_of_a_formula_at_the_values_it_has() {
        let values = |name: &str| match name {
            "Level" => Some(50.0),
            "Goal" => Some(70.0),
            "Loss" => Some(-2.0),
            _ => None,
        };
        for (formula, direction_of_level) in [
            ("=(Goal - Level) / 4", Some(Less)),
            ("=Level * 5%", Some(Greater)),
            ("=Level * Loss", Some(Less)),
            ("=Goal / Level", Some(Less)),
            ("=MAX(0, Goal - Level)", Some(Less)),
            ("=MAX(0, Level - Goal)", Some(Equal)),
            ("=-Level ^ 2", Some(Greater)),
            ("=Goal * 2", Some(Equal)),
            ("=IF(Level > 3, 1, 2)", None),
            ("=Level + Other", None),
            ("=SUM(A1:B2) + Level", None),
        ] {
            assert_eq!(direction(formula, "level", &values), direction_of_level, "{formula}");
        }
    }
}
