//! Native entry point for the portable recipe interpreter.
use calc_verdict::generator::{self, Batch};
use std::io::{self, Write};
use std::process::ExitCode;

const USAGE: &str = "usage: cargo xtask fuzz batch expand <recipe> [--batch NAME] [--func NAME] [--index A..B] [--check] [--hash]";

#[derive(Default)]
struct Options<'a> {
    batch: Option<&'a str>,
    function: Option<&'a str>,
    indices: Option<(u64, u64)>,
    check: bool,
    hash: bool,
}
impl<'a> Options<'a> {
    fn parse(args: &'a [String]) -> Result<Self, String> {
        let mut opts = Self::default();
        let mut it = args.iter().map(String::as_str);
        while let Some(flag) = it.next() {
            match flag {
                "--batch" => opts.batch = Some(it.next().ok_or("--batch needs a name")?),
                "--func" => opts.function = Some(it.next().ok_or("--func needs a function")?),
                "--index" => {
                    let span = it.next().ok_or("--index needs an inclusive range")?;
                    let (a, b) = span.split_once("..").unwrap_or((span, span));
                    let lo = a.parse::<u64>().map_err(|_| "invalid first index")?;
                    let hi = b.parse::<u64>().map_err(|_| "invalid last index")?;
                    if lo > hi {
                        return Err("the last index precedes the first".into());
                    }
                    opts.indices = Some((lo, hi));
                }
                "--check" => opts.check = true,
                "--hash" => opts.hash = true,
                _ => return Err(format!("unknown option {flag}\n{USAGE}")),
            }
        }
        Ok(opts)
    }
}

fn expand(batches: &[Batch], opts: &Options<'_>, out: &mut impl Write) -> Result<(), String> {
    let mut selected = 0;
    let mut repeats = Vec::new();
    for b in batches {
        if opts.batch.is_some_and(|name| name != b.name) {
            continue;
        }
        for (c, call) in b.calls.iter().enumerate() {
            if opts
                .function
                .is_some_and(|name| !name.eq_ignore_ascii_case(&call.function))
            {
                continue;
            }
            selected += 1;
            writeln!(
                out,
                "{} {} rows={} batch_id={} run_id={} claim={}",
                b.name,
                call.function,
                b.len(),
                b.batch_id,
                call.run_id,
                b.claim
            )
            .map_err(|e| e.to_string())?;
            if let Some((lo, hi)) = opts.indices {
                let end = hi.checked_add(1).ok_or("last index outside u64 space")?;
                b.visit(lo..end, c, |i, args| {
                    write!(out, "{i}").map_err(|e| e.to_string())?;
                    for arg in args {
                        write!(out, "\t{}", arg.token()).map_err(|e| e.to_string())?;
                    }
                    writeln!(out).map_err(|e| e.to_string())
                })?;
            }
            if opts.check || opts.hash {
                let started = std::time::Instant::now();
                let summary = b.scan(c, opts.check)?;
                let seconds = started.elapsed().as_secs_f64();
                writeln!(
                    out,
                    "  chunk0_args_sha256={} all_args_sha256={}",
                    summary.first_chunk_sha256, summary.all_args_sha256
                )
                .map_err(|e| e.to_string())?;
                writeln!(
                    out,
                    "  scan_seconds={seconds:.3} rows_per_second={:.0}",
                    summary.rows as f64 / seconds.max(f64::EPSILON)
                )
                .map_err(|e| e.to_string())?;
                if let Some(n) = summary.distinct {
                    writeln!(out, "  distinct={n} rows={}", summary.rows)
                        .map_err(|e| e.to_string())?;
                    if n != summary.rows && b.is_exhaustive() {
                        repeats.push(format!(
                            "{} {}: exhaustive claim repeats {} invocations",
                            b.name,
                            call.function,
                            summary.rows - n
                        ));
                    }
                }
            }
        }
    }
    if selected == 0 {
        return Err("no recipe call matches the selection".into());
    }
    if repeats.is_empty() {
        Ok(())
    } else {
        Err(repeats.join("\n"))
    }
}

fn command(args: &[String]) -> Result<(), String> {
    let [mode, path, flags @ ..] = args else {
        return Err(USAGE.into());
    };
    if mode != "expand" {
        return Err(USAGE.into());
    }
    let opts = Options::parse(flags)?;
    let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    let batches = generator::parse(&text).map_err(|e| format!("{path}: {e}"))?;
    let mut out = io::BufWriter::new(io::stdout().lock());
    let result = expand(&batches, &opts, &mut out);
    out.flush().map_err(|e| e.to_string())?;
    result
}

pub fn run(args: &[String]) -> ExitCode {
    match command(args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("fuzz batch: {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn check_reports_distinct_counts_before_refusing_exhaustive_repeats() {
        let batches = generator::parse(
            "gen 1\nbatch check\nclaim exhaustive\ncall F(a)\na = list 0 1 0\nspace a",
        )
        .unwrap();
        let mut output = Vec::new();
        let err = expand(
            &batches,
            &Options {
                check: true,
                ..Options::default()
            },
            &mut output,
        )
        .unwrap_err();
        assert!(err.contains("exhaustive claim repeats 1"));
        assert!(
            String::from_utf8(output)
                .unwrap()
                .contains("distinct=2 rows=3")
        );
    }
}
