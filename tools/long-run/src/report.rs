//! What a run leaves: `samples.tsv` with every number, `findings.tsv` with what each count did, `report.md` for a reader
//! and `report.html` with the curves. All but the first can be written again from it.
use crate::limits::{self, Known};
use crate::trend::{Trend, Verdict, judge};
use std::collections::BTreeMap;
use std::fmt::Write;
use std::path::Path;

/// One number of a run: after `round` rounds of `scenario`, `count` of `part` was `value`.
#[derive(Clone, Debug, PartialEq)]
pub struct Sample {
    pub scenario: String,
    pub round: f64,
    pub part: String,
    pub count: String,
    pub value: f64,
}

/// A scenario that did not come to its end, and why, and what the others said at theirs.
#[derive(Clone, Debug, PartialEq)]
pub struct Ending {
    pub scenario: String,
    pub rounds: u64,
    pub seconds: f64,
    pub fault: Option<String>,
    pub note: String,
}

pub struct Finding {
    pub scenario: String,
    pub part: String,
    pub count: String,
    pub first: f64,
    pub last: f64,
    pub trend: Trend,
    pub known: Option<String>,
    pub curve: Vec<(f64, f64)>,
}

impl Finding {
    /// Growth that nobody has accepted.
    pub fn is_new(&self) -> bool {
        self.trend.verdict == Verdict::Grows && self.known.is_none()
    }
}

pub fn findings(samples: &[Sample], known: &[Known]) -> Vec<Finding> {
    let mut curves: BTreeMap<(&str, &str, &str), Vec<(f64, f64)>> = BTreeMap::new();
    let mut order = Vec::new();
    for one in samples {
        let key = (one.scenario.as_str(), one.part.as_str(), one.count.as_str());
        let curve = curves.entry(key).or_default();
        if curve.is_empty() {
            order.push(key);
        }
        curve.push((one.round, one.value));
    }
    order.into_iter().filter_map(|key| {
        let curve = curves.remove(&key)?;
        let settled = curve[curve.len() * 3 / 10].1;
        let trend = judge(&curve, limits::floor(key.2, settled)?);
        let known = known.iter()
            .find(|one| (one.scenario == key.0 || one.scenario == "*") && one.part == key.1 && one.count == key.2 && trend.per_round <= one.most)
            .map(|one| one.why.clone());
        Some(Finding {
            scenario: key.0.into(), part: key.1.into(), count: key.2.into(), first: settled, last: curve[curve.len() - 1].1, trend, known, curve,
        })
    }).collect()
}

pub fn samples_text(samples: &[Sample]) -> String {
    let mut text = "scenario\tround\tpart\tcount\tvalue\n".to_owned();
    for one in samples {
        let _ = writeln!(text, "{}\t{}\t{}\t{}\t{:.3}", one.scenario, one.round, one.part, one.count, one.value);
    }
    text
}

fn samples_of(text: &str) -> Result<Vec<Sample>, String> {
    text.lines().skip(1).map(|line| {
        let parts: Vec<&str> = line.split('\t').collect();
        let [scenario, round, part, count, value] = parts.as_slice() else { return Err(format!("samples.tsv: {line}")) };
        let number = |text: &str| text.parse::<f64>().map_err(|_| format!("samples.tsv: {line}"));
        Ok(Sample { scenario: (*scenario).into(), round: number(round)?, part: (*part).into(), count: (*count).into(), value: number(value)? })
    }).collect()
}

fn endings_text(endings: &[Ending]) -> String {
    let mut text = "scenario\trounds\tseconds\tfault\tnote\n".to_owned();
    for one in endings {
        let clean = |text: &str| text.replace(['\t', '\n', '\r'], " ");
        let _ = writeln!(text, "{}\t{}\t{:.1}\t{}\t{}", one.scenario, one.rounds, one.seconds, clean(one.fault.as_deref().unwrap_or("")), clean(&one.note));
    }
    text
}

fn endings_of(text: &str) -> Vec<Ending> {
    text.lines().skip(1).filter_map(|line| {
        let parts: Vec<&str> = line.split('\t').collect();
        let [scenario, rounds, seconds, fault, note] = parts.as_slice() else { return None };
        Some(Ending {
            scenario: (*scenario).into(), rounds: rounds.parse().ok()?, seconds: seconds.parse().ok()?,
            fault: (!fault.is_empty()).then(|| (*fault).into()), note: (*note).into(),
        })
    }).collect()
}

fn amount(value: f64) -> String {
    match value.abs() {
        size if size >= 100.0 => format!("{value:.0}"),
        size if size >= 1.0 => format!("{value:.1}"),
        _ => format!("{value:.3}"),
    }
}

/// The kinds of handle that grew in a scenario's program, for a finding about its handles.
fn kinds(samples: &[Sample], scenario: &str) -> String {
    let mut ends: BTreeMap<&str, (f64, f64)> = BTreeMap::new();
    for one in samples.iter().filter(|one| one.scenario == scenario && one.part == "program") {
        if let Some(kind) = one.count.strip_prefix("handle:") {
            ends.entry(kind).or_insert((one.value, one.value)).1 = one.value;
        }
    }
    let mut grown: Vec<_> = ends.into_iter().map(|(kind, (first, last))| (last - first, kind)).filter(|one| one.0 > 2.0).collect();
    grown.sort_by(|one, other| other.0.total_cmp(&one.0));
    grown.iter().take(4).map(|(more, kind)| format!("{kind} +{more:.0}")).collect::<Vec<_>>().join(", ")
}

fn page_text(about: &str, samples: &[Sample], endings: &[Ending], found: &[Finding]) -> String {
    let mut text = format!("# DNA Calc in long runs on Windows\n\n{about}\n\n");
    let faults: Vec<_> = endings.iter().filter(|one| one.fault.is_some()).collect();
    let new: Vec<_> = found.iter().filter(|one| one.is_new()).collect();
    let _ = writeln!(text, "{} scenarios, {} did not come to their end, {} counts grow that are not known.\n", endings.len(), faults.len(), new.len());
    for one in faults {
        let _ = writeln!(text, "- **{}** stopped in round {}: {}", one.scenario, one.rounds + 1, one.fault.as_deref().unwrap_or_default());
    }
    let mut table = |title: &str, rows: &[&Finding]| {
        if rows.is_empty() {
            return;
        }
        let _ = writeln!(text, "\n## {title}\n\n| Scenario | Where | Count | After the warm-up | At the end | Each round |\n|---|---|---|---:|---:|---:|");
        for one in rows {
            let kinds = if one.count == "handles" && one.part == "program" { kinds(samples, &one.scenario) } else { String::new() };
            let more = one.known.clone().unwrap_or(kinds);
            let more = if more.is_empty() { more } else { format!(" ({more})") };
            let _ = writeln!(text, "| {} | {} | {}{more} | {} | {} | {} |", one.scenario, one.part, limits::name(&one.count), amount(one.first), amount(one.last), amount(one.trend.per_round));
        }
    };
    table("Grows", &new);
    table("Grows, known", &found.iter().filter(|one| one.trend.verdict == Verdict::Grows && one.known.is_some()).collect::<Vec<_>>());
    table("Went up and levels off", &found.iter().filter(|one| one.trend.verdict == Verdict::LevelsOff).collect::<Vec<_>>());
    text.push_str("\n## Every scenario\n\n| Scenario | Rounds | Seconds | Grows | At the end |\n|---|---:|---:|---:|---|\n");
    for one in endings {
        let grows = found.iter().filter(|found| found.scenario == one.scenario && found.trend.verdict == Verdict::Grows).count();
        let unknown = found.iter().filter(|found| found.scenario == one.scenario).all(|found| found.trend.verdict == Verdict::Unknown);
        let grows = if unknown { "too short to say".to_owned() } else { grows.to_string() };
        let _ = writeln!(text, "| {} | {} | {:.0} | {grows} | {} |", one.scenario, one.rounds, one.seconds, one.note);
    }
    text
}

fn html(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;")
}

fn curve(one: &Finding) -> String {
    let (wide, high) = (220.0, 56.0);
    let edge = |pick: fn(f64, f64) -> f64, of: fn(&(f64, f64)) -> f64, start: f64| one.curve.iter().map(of).fold(start, pick);
    let (left, right) = (edge(f64::min, |at| at.0, f64::MAX), edge(f64::max, |at| at.0, f64::MIN));
    let (low, top) = (edge(f64::min, |at| at.1, f64::MAX), edge(f64::max, |at| at.1, f64::MIN));
    // A change that is not worth a word must not look like one.
    let span = (top - low).max(limits::floor(&one.count, one.first).unwrap_or(1.0) * 2.0);
    let places: Vec<String> = one.curve.iter()
        .map(|(x, y)| format!("{:.1},{:.1}", (x - left) / (right - left).max(1.0) * wide, high - (y - low) / span * (high - 4.0) - 2.0)).collect();
    let (class, says) = match (one.trend.verdict, &one.known) {
        (Verdict::Grows, None) => ("grows", "grows"),
        (Verdict::Grows, Some(_)) => ("known", "grows, known"),
        (Verdict::LevelsOff, _) => ("levels", "levels off"),
        (Verdict::Unknown, _) => ("steady", "too short to say"),
        (Verdict::Steady, _) => ("steady", "steady"),
    };
    format!(
        "<figure class={class}><figcaption>{} · {}<br><b>{says}</b> {} to {}</figcaption><svg viewBox='0 0 {wide} {high}' role=img aria-label='{says}'><polyline points='{}'/></svg></figure>",
        html(&one.part), html(limits::name(&one.count)), amount(low), amount(top), places.join(" ")
    )
}

fn curves(about: &str, endings: &[Ending], found: &[Finding]) -> String {
    let mut page = format!("<!DOCTYPE html><html lang=en><meta charset=utf-8><title>DNA Calc in long runs</title><style>
body{{font:14px/1.5 system-ui,sans-serif;margin:24px auto;max-width:1200px;padding:0 16px;color:#1c2430;background:#fff}}
h2{{margin:28px 0 4px;font-size:17px}}section{{display:flex;flex-wrap:wrap;gap:10px}}figure{{margin:0;width:220px;border:1px solid #d8dde4;border-radius:6px;padding:8px}}
figcaption{{font-size:12px}}svg{{width:100%;display:block}}polyline{{fill:none;stroke:#5b6b80;stroke-width:1.5}}
.grows{{border-color:#c0362c}}.grows polyline{{stroke:#c0362c}}.grows b{{color:#c0362c}}.levels polyline,.known polyline{{stroke:#a86a00}}.fault{{color:#c0362c}}
@media(prefers-color-scheme:dark){{body{{background:#14181e;color:#dde3ea}}figure{{border-color:#333c48}}.grows b,.fault{{color:#ff8f84}}.grows polyline{{stroke:#ff8f84}}}}
</style><h1>DNA Calc in long runs on Windows</h1><p>{}</p>", html(about));
    for one in endings {
        let _ = write!(page, "<h2>{}</h2><p>{} rounds in {:.0} s. {}</p>", html(&one.scenario), one.rounds, one.seconds, html(&one.note));
        if let Some(why) = &one.fault {
            let _ = write!(page, "<p class=fault>{}</p>", html(why));
        }
        page.push_str("<section>");
        let mut own: Vec<&Finding> = found.iter().filter(|found| found.scenario == one.scenario).collect();
        own.sort_by_key(|one| match one.trend.verdict {
            Verdict::Grows => 0,
            Verdict::LevelsOff => 1,
            _ => 2,
        });
        own.iter().for_each(|one| page.push_str(&curve(one)));
        page.push_str("</section>");
    }
    page
}

/// Writes all files of a run. Whether nothing stopped and nothing unknown grows.
pub fn write(folder: &Path, about: &str, samples: &[Sample], endings: &[Ending]) -> Result<bool, String> {
    let found = findings(samples, &limits::known(limits::KNOWN)?);
    let mut lines = "scenario\tpart\tcount\tafter warm-up\tend\tper round\tverdict\tknown\n".to_owned();
    for one in &found {
        let _ = writeln!(lines, "{}\t{}\t{}\t{:.1}\t{:.1}\t{:.4}\t{:?}\t{}", one.scenario, one.part, one.count, one.first, one.last, one.trend.per_round, one.trend.verdict, one.known.as_deref().unwrap_or(""));
    }
    let report = page_text(about, samples, endings, &found);
    for (name, text) in [
        ("samples.tsv", samples_text(samples)), ("endings.tsv", endings_text(endings)), ("about.txt", about.to_owned()), ("findings.tsv", lines),
        ("report.html", curves(about, endings, &found)), ("report.md", report.clone()),
    ] {
        std::fs::write(folder.join(name), text).map_err(|why| format!("{name}: {why}"))?;
    }
    println!("{report}");
    Ok(endings.iter().all(|one| one.fault.is_none()) && !found.iter().any(Finding::is_new))
}

/// `report <out> <folder>…`: one report from the samples of several runs, such as the shares of one on several machines.
pub fn again(args: &[String]) -> Result<bool, String> {
    let [out, folders @ ..] = args else { return Err(AGAIN.into()) };
    if folders.is_empty() {
        return Err(AGAIN.into());
    }
    let (mut samples, mut endings, mut about) = (Vec::new(), Vec::new(), String::new());
    for folder in folders {
        let read = |name: &str| std::fs::read_to_string(Path::new(folder).join(name)).map_err(|why| format!("{folder}, {name}: {why}"));
        samples.extend(samples_of(&read("samples.tsv")?)?);
        endings.extend(endings_of(&read("endings.tsv")?));
        about = read("about.txt")?;
    }
    std::fs::create_dir_all(out).map_err(|why| format!("{out}: {why}"))?;
    write(Path::new(out), &about, &samples, &endings)
}

const AGAIN: &str = "usage: long-run report <out> <folder> [<folder>...]";

#[cfg(test)]
mod tests {
    use super::*;

    fn samples(grows: f64) -> Vec<Sample> {
        (0..24).flat_map(|at| {
            let one = |count: &str, value| Sample { scenario: "sheets".into(), round: f64::from(at), part: "program".into(), count: count.into(), value };
            [one("handles", 500.0 + grows * f64::from(at)), one("handle:Event", 40.0 + grows * f64::from(at)), one("gdi", 30.0)]
        }).collect()
    }

    #[test]
    fn growth_is_named_with_the_kind_of_handle_and_known_growth_is_kept_apart() {
        let samples = samples(3.0);
        let found = findings(&samples, &[]);
        assert_eq!(found.iter().filter(|one| one.is_new()).map(|one| one.count.as_str()).collect::<Vec<_>>(), ["handles"]);
        let text = page_text("", &samples, &[], &found);
        assert!(text.contains("| sheets | program | handles (Event +69) |"), "{text}");
        let known = |most| limits::known(&format!("sheets\tprogram\thandles\t{most}\tdc-1")).unwrap();
        assert!(!findings(&samples, &known(3.5)).iter().any(Finding::is_new));
        assert!(findings(&samples, &known(1.0)).iter().any(Finding::is_new), "more than was accepted");
    }

    #[test]
    fn a_report_can_be_made_again_from_its_samples() {
        let samples = samples(0.5);
        assert_eq!(samples_of(&samples_text(&samples)).unwrap(), samples);
        let endings = [Ending { scenario: "sheets".into(), rounds: 23, seconds: 4.0, fault: Some("stuck\tthere".into()), note: "left in 1 s".into() }];
        assert_eq!(endings_of(&endings_text(&endings))[0].fault.as_deref(), Some("stuck there"));
    }
}
