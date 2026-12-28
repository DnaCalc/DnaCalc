//! Differential operand selection for the x87 value models.
mod bounds;
mod inputs;
mod probe;

use crate::{hex, hw, parts};
use inputs::Rng;
use std::collections::BTreeMap;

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
    fn logarithm(self) -> bool {
        matches!(self.name, "FYL2X" | "FYL2XP1")
    }

    fn hardware(self, (y, x): Args, cw: u16) -> Answer {
        let out = hw::inst(self.name).exec(&y, &x, cw);
        if self.name == "FSINCOS" {
            assert_eq!(out.n, 2);
            [out.r[0].0, out.r[1].0]
        } else {
            [out.r[0].0, [0; 10]]
        }
    }

    fn original(self, (y, x): Args, cw: u16) -> Answer {
        if self.name == "FSINCOS" {
            let (s, c) = soft87::intel::ext_sincos(&x, cw);
            return [s.0, c.0];
        }
        let m = if self.amd { Model::Amd } else { Model::Intel };
        if self.amd && self.name == "FPTAN" {
            // Canary uses the common reference domain, smaller than the AMD reduction.
            return [soft87::amd::ext_tan(&x, cw).0, [0; 10]];
        }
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
    probe::test_grid();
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
            // Check the cheap all-mode discriminator on every selectable
            // model, including the other vendor when no such CPU is here.
            let mut rng = Rng(127);
            for &path in inputs::paths(op) {
                if op.amd || path.ends_with("-quadrant") {
                    test_focus(op, path);
                }
                for _ in 0..16 {
                    let args = inputs::draw(op, path, &mut rng);
                    let base = probe::evaluate(op, args, CW_RN, Change::None, Some(&mut trace));
                    assert_eq!(base.bits.value, op.original(args, CW_RN));
                    for (i, s) in trace.steps.iter().enumerate() {
                        if s.m == 0 {
                            continue;
                        }
                        let change = Change::Flip(i);
                        let alt = probe::evaluate(op, args, CW_RN, change, None);
                        let visible = MODES.into_iter().any(|cw| {
                            let before = probe::evaluate(op, args, cw, Change::None, None);
                            let after = probe::evaluate(op, args, cw, change, None);
                            before.bits.value != after.bits.value
                        });
                        assert_eq!(base.bits != alt.bits, visible, "{name} {path} {i}");
                    }
                }
            }
            assert!(sensitive && coefficient, "{name} amd={amd}");
        }
    }
}

// A candidate must expose a *single* adjacent coefficient in the real
// output, including the extra cut and add on the reflected atan paths.
// Keep these checks portable between the two vendors.
fn test_focus(op: Op, path: &str) {
    let filter = probe::Focus::new(op, path).unwrap();
    let mut rng = Rng(28107);
    let ((y, x), fault) = (0..300_000)
        .find_map(|_| filter.draw(&mut rng))
        .unwrap_or_else(|| panic!("no focused input for {} {path}", op.name));
    assert!(matches!(fault, Change::Coefficient(_, _, -1 | 1)));
    if op.name == "FPATAN" {
        let (sy, my) = parts(&y);
        let (sx, mx) = parts(&x);
        let quadrant = sx >= 0x8000 || (sy & 0x7fff, my) > (sx & 0x7fff, mx);
        assert_eq!(quadrant, path.ends_with("quadrant"));
        if !op.amd {
            let Change::Coefficient(group, ..) = fault else {
                unreachable!()
            };
            assert_eq!(group == "FPATAN_SMALL", path.starts_with("small"));
        }
    }
    assert!(
        MODES.into_iter().any(|cw| {
            let base = op.original((y, x), cw);
            assert_eq!(
                probe::evaluate(op, (y, x), cw, Change::None, None)
                    .bits
                    .value,
                base
            );
            probe::evaluate(op, (y, x), cw, fault, None).bits.value != base
        }),
        "{} {path} {fault:?}",
        op.name
    );
}

fn display(a: Answer) -> String {
    if a[1] == [0; 10] {
        hex(&Ext80(a[0]))
    } else {
        format!("{},{}", hex(&Ext80(a[0])), hex(&Ext80(a[1])))
    }
}

#[derive(Default, Clone, Copy)]
struct Count {
    asked: u64,
    bad: u64,
}

// Ask only after the alternative has made a visible change. Check the
// selection again, this time using all four final images, and verify that
// the temporary instrument itself changes nothing when switched off.
fn ask(op: Op, args: Args, selection: &str, change: Change, count: &mut Count) -> bool {
    let mut bad = false;
    let mut visible = false;
    for cw in MODES {
        let base = op.original(args, cw);
        if change != Change::None {
            let check = probe::evaluate(op, args, cw, Change::None, None);
            assert_eq!(base, check.bits.value, "instrumentation drift");
            if !visible {
                visible = probe::evaluate(op, args, cw, change, None).bits.value != base;
            }
        }
        let measured = op.hardware(args, cw);
        if measured != base {
            println!(
                "diff\t{}\t{cw:04x}\t{}\t{}\t{}\t{}\t{selection}",
                op.name,
                hex(&args.0),
                hex(&args.1),
                display(measured),
                display(base)
            );
            bad = true;
        }
    }
    assert!(
        change == Change::None || visible,
        "invisible {change:?} {args:?}"
    );
    count.asked += 1;
    count.bad += u64::from(bad);
    bad
}

fn separate(
    op: Op,
    args: Args,
    base: &probe::Outcome,
    alt: &probe::Outcome,
    r: &mut Rng,
) -> Option<Args> {
    if base.bits != alt.bits {
        return Some(args);
    }
    if !op.logarithm() || base.same_log(alt) {
        return None;
    }
    // The logarithm is independent of y. Only multiply again until the
    // low bit straddles a rounding boundary in at least one mode.
    for _ in 0..64 {
        let y = r.normal(0);
        if MODES
            .iter()
            .any(|&cw| base.product(y, cw) != alt.product(y, cw))
        {
            return Some((y, args.1));
        }
    }
    None
}

#[derive(Default)]
struct Stage {
    seen: u64,
    close: u64,
    ties: u64,
    fine: u64,
    count: Count,
}

// Estimate the slope at an extended operand with a second trace. Only
// use it on the same reduction path, with the same intermediate scale.
fn correction(a: probe::Step, b: probe::Step, stride: i64) -> Option<i64> {
    if (a.site, a.neg, a.e) != (b.site, b.neg, b.e) || a.m == 0 || a.m == b.m {
        return None;
    }
    let dm = (b.m >> 1) as i128 - (a.m >> 1) as i128;
    let slope = dm as f64 / (1u128 << (127 - a.site.bits)) as f64 / stride as f64;
    let d = a.to_edge() / slope;
    (d.abs() >= 0.5 && d.abs() < (1u64 << 40) as f64).then(|| d.round() as i64)
}

fn moved(op: Op, (y, x): Args, d: i64) -> Args {
    if op.name == "FPATAN" {
        if parts(&y).0 & 0x7fff <= parts(&x).0 & 0x7fff {
            return (inputs::step(y, d), x);
        }
    }
    (y, inputs::step(x, d))
}

struct Options {
    seed: u64,
    draws: u64,
    goal: u64,
    window: u32,
    focus: Option<u64>,
}

impl Options {
    fn attempts(&self) -> u64 {
        self.focus.unwrap_or(self.draws.saturating_mul(4))
    }
}

// No processor calls or vendor scores here. Try each immediate neighbour
// separately in the temporary copy, using only focused operands. Seed the
// list of axes independently so even a filter returning nothing reports
// every missed control.
fn controls(op: Op, path: &str, opt: &Options, rng: &mut Rng) {
    let filter = probe::Focus::new(op, path).expect("path has no focused search");
    let sample = inputs::draw(op, path, &mut Rng(127));
    let mut trace = Trace::default();
    probe::evaluate(op, sample, CW_RN, Change::None, Some(&mut trace));
    let mut bounds = bounds::Bounds::controls();
    bounds.init(&trace.groups);
    assert!(!trace.groups.is_empty());
    let (mut attempted, mut kept) = (0, 0);
    for _ in 0..opt.attempts() {
        attempted += 1;
        let Some((args, change)) = filter.draw(rng) else {
            continue;
        };
        kept += 1;
        let base = probe::evaluate(op, args, CW_RN, Change::None, Some(&mut trace));
        assert_eq!(base.bits.value, op.original(args, CW_RN));
        if change != Change::None {
            let alt = probe::evaluate(op, args, CW_RN, change, None);
            assert_ne!(base.bits, alt.bits, "invisible {change:?} {args:?}");
        }
        bounds.init(&trace.groups);
        bounds.learn(op, args, &base);
        if bounds.finished() {
            break;
        }
    }
    println!("controls\t{}\t{path}\t{attempted}\t{kept}", op.name);
    bounds.report(op, path);
}

fn midpoints(op: Op, path: &str, opt: &Options, rng: &mut Rng, totals: &mut Count) {
    let mut stages: BTreeMap<(usize, probe::Site), Stage> = BTreeMap::new();
    let mut trace = Trace::default();
    let mut slope = Trace::default();
    let mut tries = 0u64;
    let mut bounds = bounds::Bounds::default();
    let mut constant_control = None;
    let mut constant_caught = false;
    let mut planted = None;
    let mut caught = false;
    let filter = probe::Focus::new(op, path);
    let focus = if filter.is_some() { opt.attempts() } else { 0 };
    let mut directed = Count::default();
    let mut kept = 0;
    // With no general draws, replay the control stream independently
    // of any additional y choices in stage and endpoint checks.
    let mut stream = (opt.draws == 0).then_some(Rng(rng.0));
    for draw in 0..opt.draws.saturating_add(focus) {
        let focused = draw >= opt.draws;
        let (mut args, target) = if focused {
            let Some(pick) = filter
                .as_ref()
                .unwrap()
                .draw(stream.as_mut().unwrap_or(rng))
            else {
                continue;
            };
            kept += 1;
            pick
        } else {
            (inputs::draw(op, path, rng), Change::None)
        };
        let mut base = probe::evaluate(op, args, CW_RN, Change::None, Some(&mut trace));
        if trace.steps.is_empty() {
            continue;
        }
        // Walk the sites in turn. Alternate slope solutions with fresh
        // draws, since some sites have a discrete grid of attainable tails.
        if !focused && draw % 4 != 3 {
            let i = (draw as usize / 4) % trace.steps.len();
            let stride = 1 << 30;
            probe::evaluate(
                op,
                moved(op, args, stride),
                CW_RN,
                Change::None,
                Some(&mut slope),
            );
            let shift = if draw % 4 != 0 && !trace.align.is_empty() {
                let j = if draw % 4 == 1 {
                    trace.align.len() - 1
                } else {
                    rng.below(trace.align.len() as u64) as usize
                };
                slope
                    .align
                    .get(j)
                    .and_then(|&b| correction(trace.align[j], b, stride))
            } else {
                slope
                    .steps
                    .get(i)
                    .and_then(|&b| correction(trace.steps[i], b, stride))
            };
            if let Some(d) = shift {
                args = moved(op, args, d);
                base = probe::evaluate(op, args, CW_RN, Change::None, Some(&mut trace));
            }
        }
        tries += 1;
        bounds.init(&trace.groups);
        // A one-step coefficient change can propagate through an
        // addition even outside the generic stage window.
        if let Change::Coefficient(group, index, delta) = target {
            let id = format!("{path}/{group}[{index}]/{delta:+}");
            if !ask(op, args, &id, target, &mut directed) {
                bounds.learn(op, args, &base);
            }
        }
        if constant_control.is_none() {
            constant_control = trace
                .groups
                .first()
                .map(|&(group, _)| Change::Coefficient(group, 0, 1));
        }
        if planted.is_none() {
            planted = trace.steps.iter().rposition(|s| s.site.mode == 'N');
        }
        for (i, &step) in trace.steps.iter().enumerate() {
            let stage = stages.entry((i, step.site)).or_default();
            if stage.count.asked >= opt.goal {
                continue;
            }
            stage.seen += 1;
            if step.m == 0 || step.distance > 1u64 << (64 - opt.window) {
                continue;
            }
            stage.close += 1;
            let fault = Change::Flip(i);
            let alt = probe::evaluate(op, args, CW_RN, fault, None);
            let Some(chosen) = separate(op, args, &base, &alt, rng) else {
                continue;
            };
            let bad = ask(op, chosen, &format!("{path}/{i}"), fault, &mut stage.count);
            totals.asked += 1;
            totals.bad += u64::from(bad);
            if !bad {
                let baseline = probe::evaluate(op, chosen, CW_RN, Change::None, None);
                bounds.learn(op, chosen, &baseline);
                if !constant_caught && let Some(c) = constant_control {
                    constant_caught = MODES.iter().any(|&cw| {
                        probe::evaluate(op, chosen, cw, c, None).bits.value
                            != op.original(chosen, cw)
                    });
                }
            }
            stage.ties += u64::from(step.distance == 0);
            stage.fine += u64::from(step.distance <= 1u64 << 54);
            if !caught
                && !bad
                && let Some(j) = planted
            {
                caught = MODES.into_iter().any(|cw| {
                    let v = probe::evaluate(op, chosen, cw, Change::Chop(j), None);
                    v.bits.value != op.original(chosen, cw)
                });
            }
        }
        bounds.target(op, args, &base, rng);
    }
    if focus > 0 {
        println!("focus\t{}\t{path}\t{focus}\t{kept}", op.name);
        if directed.asked > 0 {
            println!(
                "directed\t{}\t{path}\t{}\t{}",
                op.name, directed.asked, directed.bad
            );
        }
        totals.asked += directed.asked;
        totals.bad += directed.bad;
    }
    bounds.report(op, path);
    totals.asked += bounds.count.asked;
    totals.bad += bounds.count.bad;
    println!(
        "control\t{}\t{path}\tcoefficient\t{constant_control:?}\t{constant_caught}\t{tries}",
        op.name
    );
    for ((i, site), c) in stages {
        println!(
            "stage\t{}\t{path}\t{i}\t{}{}\t{}:{}\t{}\t{}\t{}\t{}\t{}\t{}",
            op.name,
            site.mode,
            site.bits,
            site.line,
            site.column,
            c.seen,
            c.close,
            c.count.asked,
            c.fine,
            c.ties,
            c.count.bad
        );
    }
    println!(
        "control\t{}\t{path}\tchop\t{planted:?}\t{caught}\t{tries}",
        op.name
    );
}

pub fn run(args: &[String]) {
    let mut amd = false;
    let mut only = None;
    let mut path_filter = None;
    let mut cases = 65536;
    let mut phase = "all";
    let mut opt = Options {
        seed: 1,
        draws: 1_000_000,
        goal: 10_000,
        window: 5,
        focus: None,
    };
    let mut it = args.iter();
    while let Some(k) = it.next() {
        let v = it.next().expect("expected option value");
        match k.as_str() {
            "--cases" => cases = v.parse().unwrap(),
            "--phase" => {
                assert!(matches!(v.as_str(), "samples" | "controls" | "all"));
                phase = v;
            }
            "--only" => only = Some(v.as_str()),
            "--path" => path_filter = Some(v.as_str()),
            "--model" => {
                amd = match v.as_str() {
                    "intel" => false,
                    "amd" => true,
                    _ => panic!("expected intel or amd"),
                }
            }
            "--seed" => opt.seed = v.parse().unwrap(),
            "--goal" => opt.goal = v.parse().unwrap(),
            "--draws" => opt.draws = v.parse().unwrap(),
            "--focus" => opt.focus = Some(v.parse().unwrap()),
            "--window" => opt.window = v.parse().unwrap(),
            _ => panic!("unknown search option {k}"),
        }
    }
    assert!(opt.goal > 0 && (1..=63).contains(&opt.window));
    assert!(
        opt.draws > 0 || opt.attempts() > 0,
        "--draws 0 needs --focus N, or the search asks nothing"
    );
    let samples_only = phase == "samples";
    let controls_only = phase == "controls";
    let required = if amd { "AuthenticAMD" } else { "GenuineIntel" };
    if controls_only {
        println!(
            "software-controls\t{required}\tseed={}\tfocus={}",
            opt.seed,
            opt.attempts()
        );
    } else {
        // Only the CPUID vendor is needed for search.
        let cpu = hw::fingerprint(Some("unknown"));
        let vendor = &cpu.iter().find(|t| t.0 == "vendor").unwrap().1;
        if vendor != required {
            eprintln!("search requires {required}, this processor reports {vendor}");
            std::process::exit(2);
        }
        println!(
            "search\t{vendor}\tseed={}\tdraws={}\tgoal={}\twindow={}\tcases={cases}",
            opt.seed, opt.draws, opt.goal, opt.window
        );
        println!(
            "columns\tinstruction\tpath\tindex\tmode+bits\tline:column\tseen\tclose\tasked\twithin-1/1024\ton-boundary\tdiffer"
        );
    }
    assert!(
        !(samples_only && path_filter.is_some()),
        "select a path only for the midpoint search"
    );
    let mut ran = false;
    let mut differ = false;
    for (n, &name) in NAMES[..if amd { 4 } else { 8 }].iter().enumerate() {
        if only.is_some_and(|s| s != name) {
            continue;
        }
        let op = Op { name, amd };
        let mut total = Count::default();
        for (p, &path) in inputs::paths(op).iter().enumerate() {
            if path_filter.is_some_and(|v| v != path) {
                continue;
            }
            ran = true;
            let mut rng = Rng(opt.seed ^ ((n as u64) << 48) ^ ((p as u64) << 56));
            if controls_only {
                controls(op, path, &opt, &mut rng);
            } else if !samples_only {
                midpoints(op, path, &opt, &mut rng, &mut total);
            }
        }
        if controls_only {
            continue;
        }
        if path_filter.is_none() {
            let mut rng = Rng(opt.seed ^ ((n as u64) << 48) ^ 0xf000000000000000);
            for selection in ["limits", "cancellation", "forms", "chains"] {
                let mut count = Count::default();
                let mut emit = |args| {
                    ask(op, args, selection, Change::None, &mut count);
                };
                match selection {
                    "limits" => inputs::limits(op, &mut rng, &mut emit),
                    "cancellation" => inputs::cancellation(op, &mut rng, &mut emit),
                    "forms" => inputs::forms(op, &mut rng, cases, &mut emit),
                    _ => inputs::chains(op, opt.seed, cases, &mut emit),
                }
                println!(
                    "sample\t{name}\t{selection}\t{}\t{}",
                    count.asked, count.bad
                );
                total.asked += count.asked;
                total.bad += count.bad;
            }
        }
        println!(
            "total\t{name}\t{required}\t{}\t{}\t{}",
            opt.seed, total.asked, total.bad
        );
        differ |= total.bad > 0;
    }
    assert!(ran, "no matching instruction and path");
    if differ {
        std::process::exit(1);
    }
}
