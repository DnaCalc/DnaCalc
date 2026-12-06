//! Native entry points for generator batches (`docs/research/smart-fuzzer-plan.md`, sections 3–5):
//! - `expand`: portable recipe expansion, input hashes, and 128-bit distinct checks (GB.1)
//! - `eval`: watched chunk evaluation through the shared direct `CalcValue` witness route (GB.2)
//! - `run`: verify and resume checked Excel captures (GB.3a)
//! - `diff`: same-host engine comparison across builds, revisions, or numeric backends (GB.2)

#[path = "batch_excel.rs"]
mod excel;

use super::batch_worker::{ChunkSummary, MAX_THREADS, eval_chunk_worker};
use crate::corpus_batch::bounded;
use calc_verdict::batch::{AnswerDigestHasher, CHUNK_ROWS, ValueToken};
use calc_verdict::generator::{self, Batch};
use serde_json::json;
use std::collections::BTreeMap;
use std::fs;
use std::io::{self, BufRead, BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

const USAGE: &str = "\
usage:
  cargo xtask fuzz batch expand <recipe> [--batch NAME] [--func NAME] [--index A..B] [--check] [--hash]
  cargo xtask fuzz batch eval <recipe> [--batch NAME] [--func NAME] [--index A..B] [--threads N] [--chunk-timeout S] [--engine BIN] [--rev REV] [--profile dev|release|perf] [--soft-x87] [--work-dir DIR] [--out PATH]
  cargo xtask fuzz batch run <recipe> --batch NAME --func BINOM.DIST --out-dir DIR [--endpoint PATH] [--engine BIN] [--seconds N] [--max-chunks N] [--verify-only [--status]]
  cargo xtask fuzz batch diff <recipe> [--batch NAME] [--func NAME] [--index A..B] [--threads N] [--chunk-timeout S] [--before-rev REV] [--before-bin BIN] [--before-soft-x87] [--after-rev REV] [--after-bin BIN] [--after-soft-x87] [--profile dev|release|perf] [--work-dir DIR] [--out PATH] [--limit K] [--ask DIR] [--endpoint PATH]";

#[derive(Default)]
struct ExpandOptions<'a> {
    batch: Option<&'a str>,
    function: Option<&'a str>,
    indices: Option<(u64, u64)>,
    check: bool,
    hash: bool,
}

impl<'a> ExpandOptions<'a> {
    fn parse(args: &'a [String]) -> Result<Self, String> {
        let mut opts = Self::default();
        let mut it = args.iter().map(String::as_str);
        while let Some(flag) = it.next() {
            match flag {
                "--batch" => opts.batch = Some(it.next().ok_or("--batch needs a name")?),
                "--func" => opts.function = Some(it.next().ok_or("--func needs a function")?),
                "--index" => {
                    opts.indices = Some(parse_index_range(
                        it.next().ok_or("--index needs an inclusive range")?,
                    )?)
                }
                "--check" => opts.check = true,
                "--hash" => opts.hash = true,
                _ => return Err(format!("unknown option {flag}\n{USAGE}")),
            }
        }
        Ok(opts)
    }
}

fn parse_index_range(span: &str) -> Result<(u64, u64), String> {
    let (a, b) = span.split_once("..").unwrap_or((span, span));
    let lo = a.parse::<u64>().map_err(|_| "invalid first index")?;
    let hi = b.parse::<u64>().map_err(|_| "invalid last index")?;
    if lo > hi {
        return Err("the last index precedes the first".into());
    }
    Ok((lo, hi))
}

fn expand(batches: &[Batch], opts: &ExpandOptions<'_>, out: &mut impl Write) -> Result<(), String> {
    let mut selected = 0;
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
                let started = Instant::now();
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
                }
            }
        }
    }
    if selected == 0 {
        return Err("no recipe call matches the selection".into());
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// Direct witness chunk evaluation & watched child execution (GB.2)

struct ScratchDir(PathBuf);

impl ScratchDir {
    fn new(parent: &Path) -> Result<Self, String> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        let parent = fs::canonicalize(parent).map_err(|e| e.to_string())?;
        loop {
            let serial = NEXT.fetch_add(1, Ordering::Relaxed);
            let path = parent.join(format!("batch-{}-{serial}", std::process::id()));
            match fs::create_dir(&path) {
                Ok(()) => return Ok(Self(path)),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(format!("{}: {error}", path.display())),
            }
        }
    }
}

impl Drop for ScratchDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

struct ChunkRunner<'a> {
    scratch: &'a Path,
    recipe: &'a Path,
    threads: usize,
    timeout: Duration,
}

impl ChunkRunner<'_> {
    fn run(
        &self,
        engine: &Path,
        batch: &str,
        call: usize,
        range: std::ops::Range<u64>,
        emit_tokens: bool,
    ) -> Result<(ChunkSummary, Vec<ValueToken>), String> {
        let log = self.scratch.join("worker.log");
        let mut command = Command::new(engine);
        command
            .args(["fuzz", "batch", "__eval_chunk"])
            .arg(self.recipe)
            .args([
                batch,
                &call.to_string(),
                &range.start.to_string(),
                &range.end.to_string(),
                &self.threads.to_string(),
                if emit_tokens { "tokens" } else { "summary" },
            ])
            .stdin(Stdio::null());
        let name = format!("{batch} range {}..{}", range.start, range.end);
        let result = match bounded(&mut command, &log, self.timeout) {
            Ok(status) if status.success() => {
                let file = fs::File::open(&log).map_err(|error| error.to_string())?;
                parse_worker_output(BufReader::new(file), range.end - range.start, emit_tokens)
            }
            Ok(status) => {
                let detail = fs::read_to_string(&log).unwrap_or_default();
                Err(format!(
                    "chunk worker exited with {status}: {}",
                    detail.trim()
                ))
            }
            Err(failure) => Err(failure.message),
        };
        let _ = fs::remove_file(log);
        result.map_err(|error| format!("{name}: {error}"))
    }
}

fn parse_worker_output(
    mut reader: impl BufRead,
    expected_rows: u64,
    emit_tokens: bool,
) -> Result<(ChunkSummary, Vec<ValueToken>), String> {
    let mut header = String::new();
    reader.read_line(&mut header).map_err(|e| e.to_string())?;
    let parts: Vec<_> = header.trim_end_matches(['\r', '\n']).split('\t').collect();
    let [
        "META",
        arg_digest,
        answer_digest,
        numbers,
        errors,
        other,
        faults,
    ] = parts.as_slice()
    else {
        return Err(format!("malformed worker META line: {header:?}"));
    };
    for digest in [arg_digest, answer_digest] {
        if digest.len() != 64
            || !digest
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            return Err(format!("invalid worker digest {digest:?}"));
        }
    }
    let count = |text: &str| {
        text.parse::<u64>()
            .map_err(|_| format!("invalid worker count {text:?}"))
    };
    let summary = ChunkSummary {
        arg_digest: (*arg_digest).to_owned(),
        answer_digest: (*answer_digest).to_owned(),
        numbers: count(numbers)?,
        errors: count(errors)?,
        other: count(other)?,
        faults: count(faults)?,
    };
    let reported = [
        summary.numbers,
        summary.errors,
        summary.other,
        summary.faults,
    ]
    .into_iter()
    .try_fold(0u64, u64::checked_add);
    if reported != Some(expected_rows) {
        return Err(format!("worker counts do not total {expected_rows} rows"));
    }
    let mut lines = reader.lines();
    if !emit_tokens {
        if lines.next().is_some() {
            return Err("unexpected data after worker summary".into());
        }
        return Ok((summary, Vec::new()));
    }
    let mut tokens = Vec::with_capacity(expected_rows as usize);
    let mut hasher = AnswerDigestHasher::new(&summary.arg_digest);
    for line in lines {
        if tokens.len() as u64 == expected_rows {
            return Err("worker returned extra answer tokens".into());
        }
        let line = line.map_err(|e| e.to_string())?;
        tokens.push(ValueToken::decode(&line)?);
        hasher.push_token_str(&line);
    }
    if tokens.len() as u64 != expected_rows || hasher.finish_hex() != summary.answer_digest {
        return Err("worker tokens disagree with their summary".into());
    }
    Ok((summary, tokens))
}

// ---------------------------------------------------------------------------------------------
// Standalone historical / variant engine builder for same-host diff & profile comparison

#[derive(Clone, Debug, Default)]
struct EngineSpec {
    rev: Option<String>,
    bin: Option<PathBuf>,
    soft_x87: bool,
    profile: String,
}

impl EngineSpec {
    /// The engine's x87 backend: this process's CalcFunc, or a standalone build with or without
    /// `soft-x87` (no other x87 feature); `None` for a prebuilt engine, whose features are not
    /// known here.
    fn backend(&self) -> Option<&'static str> {
        if self.bin.is_some() {
            None
        } else if !self.needs_standalone_build() {
            Some(calc_func::x87_backend_name())
        } else if self.soft_x87 || !cfg!(target_arch = "x86_64") {
            Some("soft-amd")
        } else {
            Some("hard")
        }
    }

    /// The platform class the engine runs on here (PF.3; design section 7), `unknown` for a
    /// prebuilt engine.
    fn platform_class(&self, host: Option<&crate::platform::Fingerprint>) -> String {
        self.backend().map_or_else(
            || "unknown".to_owned(),
            |backend| crate::platform::class(backend, host),
        )
    }

    fn needs_standalone_build(&self) -> bool {
        self.bin.is_none()
            && (self.rev.is_some()
                || self.soft_x87
                || (!self.profile.is_empty() && self.profile != "current"))
    }
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<(), String> {
    fs::create_dir_all(dst).map_err(|e| format!("{}: {e}", dst.display()))?;
    for entry in fs::read_dir(src).map_err(|e| format!("{}: {e}", src.display()))? {
        let entry = entry.map_err(|e| e.to_string())?;
        let ty = entry.file_type().map_err(|e| e.to_string())?;
        let from = entry.path();
        let to = dst.join(entry.file_name());
        if ty.is_dir() {
            copy_dir_recursive(&from, &to)?;
        } else if ty.is_file() {
            fs::copy(&from, &to)
                .map_err(|e| format!("copy {} -> {}: {e}", from.display(), to.display()))?;
        }
    }
    Ok(())
}

fn strip_toml_key_array(toml_text: &str, key: &str, replacement: Option<&str>) -> String {
    let mut out = String::with_capacity(toml_text.len());
    let mut lines = toml_text.lines();
    let mut replaced = false;
    while let Some(line) = lines.next() {
        let trimmed = line.trim_start();
        if !replaced
            && let Some(rest) = trimmed.strip_prefix(key)
            && rest.trim_start().starts_with('=')
        {
            replaced = true;
            if let Some(rep) = replacement {
                out.push_str(rep);
                out.push('\n');
            }
            let mut bracket_depth: i32 = line
                .bytes()
                .map(|b| match b {
                    b'[' => 1,
                    b']' => -1,
                    _ => 0,
                })
                .sum();
            while bracket_depth > 0
                && let Some(cont) = lines.next()
            {
                bracket_depth += cont
                    .bytes()
                    .map(|b| match b {
                        b'[' => 1,
                        b']' => -1,
                        _ => 0,
                    })
                    .sum::<i32>();
            }
            continue;
        }
        out.push_str(line);
        out.push('\n');
    }
    out
}

const STANDALONE_WORKER_MAIN: &str = r#"
#![allow(dead_code)]
#[path = "../../call.rs"]
mod witness_call;
mod batch_worker;

fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.as_slice() {
        [fuzz, batch, worker, rest @ ..]
            if fuzz == "fuzz" && batch == "batch" && worker == "__eval_chunk" =>
        {
            batch_worker::eval_chunk_worker(rest)
        }
        _ => Err("expected fuzz batch __eval_chunk".into()),
    };
    match result {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            std::process::ExitCode::FAILURE
        }
    }
}
"#;

const ENGINE_CRATES: [&str; 3] = [
    "crates/calc-value",
    "crates/calc-catalogue",
    "crates/calc-func",
];

fn resolve_engine_binary(
    root: &Path,
    spec: &EngineSpec,
    work_dir: &Path,
) -> Result<PathBuf, String> {
    if let Some(bin) = &spec.bin {
        if spec.rev.is_some() || spec.soft_x87 {
            return Err(
                "a prebuilt engine cannot be combined with a revision or --soft-x87".into(),
            );
        }
        return fs::canonicalize(bin).map_err(|e| format!("{}: {e}", bin.display()));
    }
    if !spec.needs_standalone_build() {
        return std::env::current_exe().map_err(|e| e.to_string());
    }
    let stage = ScratchDir::new(work_dir)?;
    let path = &stage.0;
    let target = path.join("target");
    let profile = match spec.profile.as_str() {
        "" | "current" | "release" => "release",
        "dev" => "dev",
        "perf" => "perf",
        other => {
            return Err(format!(
                "unsupported profile {other} (expected dev, release, or perf)"
            ));
        }
    };
    let revision = if let Some(rev) = &spec.rev {
        let hash = run_output(Command::new("git").current_dir(root).args([
            "rev-parse",
            "--verify",
            "--end-of-options",
            &format!("{rev}^{{commit}}"),
        ]))?;
        let hash = hash.trim();
        let tar_path = path.join("archive.tar");
        run_output(
            Command::new("git")
                .current_dir(root)
                .args(["archive", "--format=tar", "-o"])
                .arg(&tar_path)
                .args([hash, "Cargo.toml", "Cargo.lock"])
                .args(ENGINE_CRATES),
        )?;
        run_output(
            Command::new("tar")
                .arg("-xf")
                .arg(&tar_path)
                .arg("-C")
                .arg(path),
        )?;
        Some(hash.to_owned())
    } else {
        for rel in ["Cargo.toml", "Cargo.lock"] {
            fs::copy(root.join(rel), path.join(rel)).map_err(|e| e.to_string())?;
        }
        for rel in ENGINE_CRATES {
            copy_dir_recursive(&root.join(rel), &path.join(rel))?;
        }
        None
    };

    let verdict = "tools/calc-verdict";
    copy_dir_recursive(
        &root.join(verdict).join("src"),
        &path.join(verdict).join("src"),
    )?;
    fs::copy(
        root.join(verdict).join("Cargo.toml"),
        path.join(verdict).join("Cargo.toml"),
    )
    .map_err(|e| e.to_string())?;
    fs::write(
        path.join("call.rs"),
        include_bytes!("../../../../crates/calc-func/tests/witnesses/call.rs"),
    )
    .map_err(|e| e.to_string())?;

    let root_toml = fs::read_to_string(path.join("Cargo.toml")).map_err(|e| e.to_string())?;
    let rewritten = strip_toml_key_array(
        &root_toml,
        "members",
        Some(
            r#"members = ["crates/calc-value", "crates/calc-catalogue", "crates/calc-func", "tools/calc-verdict", "worker"]"#,
        ),
    );
    let rewritten = strip_toml_key_array(&rewritten, "exclude", None);
    let rewritten = strip_toml_key_array(&rewritten, "default-members", None);
    fs::write(path.join("Cargo.toml"), rewritten).map_err(|e| e.to_string())?;

    let worker_dir = path.join("worker/src");
    fs::create_dir_all(&worker_dir).map_err(|e| e.to_string())?;
    let features = if spec.soft_x87 {
        r#", features = ["soft-x87"]"#
    } else {
        ""
    };
    let worker_toml = format!(
        r#"[package]
name = "batch-eval-worker"
version.workspace = true
edition.workspace = true
publish.workspace = true
license.workspace = true

[dependencies]
calc-func = {{ path = "../crates/calc-func"{features} }}
calc-verdict = {{ path = "../tools/calc-verdict" }}
serde_json = "=1.0.154"
"#
    );
    fs::write(path.join("worker/Cargo.toml"), worker_toml).map_err(|e| e.to_string())?;
    fs::write(worker_dir.join("main.rs"), STANDALONE_WORKER_MAIN).map_err(|e| e.to_string())?;
    fs::write(
        worker_dir.join("batch_worker.rs"),
        include_bytes!("batch_worker.rs"),
    )
    .map_err(|e| e.to_string())?;

    // The historical workspace lock supplies dependency versions. Cargo adds the worker package
    // and removes workspace members that did not participate in the exported kernel build.
    // Keep the Cargo executable selected by the launcher for the historical build.
    let mut build = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into())); // ubs:ignore — local toolchain selection, independent of the recipe
    build
        .current_dir(path)
        .env("CARGO_TARGET_DIR", &target)
        .args([
            "build",
            "--offline",
            "-p",
            "batch-eval-worker",
            "--profile",
            profile,
        ]);
    run_output(&mut build)?;
    let exe = format!("batch-eval-worker{}", std::env::consts::EXE_SUFFIX);
    let subdir = if profile == "dev" { "debug" } else { profile };
    let result = work_dir.join(format!(
        "{}-{exe}",
        path.file_name().unwrap().to_string_lossy()
    ));
    fs::copy(target.join(subdir).join(exe), &result).map_err(|e| e.to_string())?;
    eprintln!(
        "batch worker: revision={} profile={profile} backend={} executable={}",
        revision.as_deref().unwrap_or("working tree"),
        if spec.soft_x87 {
            "soft-x87"
        } else {
            "native default"
        },
        result.display()
    );
    Ok(result)
}

fn run_output(command: &mut Command) -> Result<String, String> {
    let output = command.output().map_err(|e| format!("{command:?}: {e}"))?;
    if !output.status.success() {
        return Err(format!(
            "{command:?} exited with {}:\n{}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    String::from_utf8(output.stdout).map_err(|e| e.to_string())
}

// ---------------------------------------------------------------------------------------------
// `eval` and `diff` CLI commands

struct EvalOptions<'a> {
    batch: Option<&'a str>,
    function: Option<&'a str>,
    indices: Option<(u64, u64)>,
    threads: usize,
    chunk_timeout: u64,
    engine: EngineSpec,
    work_dir: PathBuf,
    out_path: Option<PathBuf>,
}

impl<'a> EvalOptions<'a> {
    fn parse(args: &'a [String]) -> Result<Self, String> {
        let mut opts = Self {
            batch: None,
            function: None,
            indices: None,
            threads: 8,
            chunk_timeout: 60,
            engine: EngineSpec {
                profile: "current".into(),
                ..Default::default()
            },
            work_dir: PathBuf::from("target/batch-workers"),
            out_path: None,
        };
        let mut it = args.iter().map(String::as_str);
        while let Some(flag) = it.next() {
            match flag {
                "--batch" => opts.batch = Some(it.next().ok_or("--batch needs a name")?),
                "--func" => opts.function = Some(it.next().ok_or("--func needs a function")?),
                "--index" => {
                    opts.indices = Some(parse_index_range(it.next().ok_or("--index needs A..B")?)?)
                }
                "--threads" => {
                    opts.threads = it
                        .next()
                        .ok_or("--threads needs a positive integer")?
                        .parse::<usize>()
                        .ok()
                        .filter(|&n| (1..=MAX_THREADS).contains(&n))
                        .ok_or_else(|| format!("--threads must be 1..={MAX_THREADS}"))?;
                }
                "--chunk-timeout" => {
                    opts.chunk_timeout = it
                        .next()
                        .ok_or("--chunk-timeout needs seconds")?
                        .parse::<u64>()
                        .ok()
                        .filter(|&n| n > 0)
                        .ok_or("--chunk-timeout needs positive seconds")?;
                }
                "--engine" => {
                    opts.engine.bin =
                        Some(PathBuf::from(it.next().ok_or("--engine needs a path")?));
                }
                "--rev" => {
                    opts.engine.rev = Some(it.next().ok_or("--rev needs a commit")?.to_owned());
                }
                "--profile" => {
                    opts.engine.profile = it
                        .next()
                        .ok_or("--profile needs dev|release|perf")?
                        .to_owned();
                }
                "--soft-x87" => opts.engine.soft_x87 = true,
                "--work-dir" => {
                    opts.work_dir = PathBuf::from(it.next().ok_or("--work-dir needs a directory")?);
                }
                "--out" => {
                    opts.out_path = Some(PathBuf::from(it.next().ok_or("--out needs a path")?));
                }
                _ => return Err(format!("unknown option {flag}\n{USAGE}")),
            }
        }
        Ok(opts)
    }
}

fn chunk_ranges(
    total_len: u64,
    indices: Option<(u64, u64)>,
) -> Result<impl Iterator<Item = (u64, std::ops::Range<u64>)>, String> {
    let (lo, hi_excl) = match indices {
        Some((lo, hi)) => {
            let end = hi.checked_add(1).ok_or("last index outside u64 space")?;
            if end > total_len {
                return Err(format!("range {lo}..={hi} outside 0..{total_len}"));
            }
            (lo, end)
        }
        None => (0, total_len),
    };
    let mut cur = lo;
    Ok(std::iter::from_fn(move || {
        if cur == hi_excl {
            return None;
        }
        let chunk_num = cur / CHUNK_ROWS;
        let chunk_end = cur
            .saturating_add(CHUNK_ROWS - cur % CHUNK_ROWS)
            .min(hi_excl);
        let range = cur..chunk_end;
        cur = chunk_end;
        Some((chunk_num, range))
    }))
}

fn eval_command(
    recipe_text: &str,
    batches: &[Batch],
    opts: &EvalOptions<'_>,
    out: &mut impl Write,
) -> Result<(), String> {
    let root = std::env::current_dir().map_err(|e| e.to_string())?;
    let scratch = ScratchDir::new(&opts.work_dir)?;
    let recipe = scratch.0.join("recipe.gen");
    fs::write(&recipe, recipe_text).map_err(|e| e.to_string())?;
    let engine_bin = resolve_engine_binary(&root, &opts.engine, &scratch.0)?;
    let host = crate::platform::Fingerprint::of_host();
    let class = opts.engine.platform_class(host.as_ref());
    let runner = ChunkRunner {
        scratch: &scratch.0,
        recipe: &recipe,
        threads: opts.threads,
        timeout: Duration::from_secs(opts.chunk_timeout),
    };

    let mut file_out = match &opts.out_path {
        Some(p) => {
            if let Some(parent) = p.parent().filter(|d| !d.as_os_str().is_empty()) {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            Some(BufWriter::new(
                fs::File::create(p).map_err(|e| format!("{}: {e}", p.display()))?,
            ))
        }
        None => None,
    };

    let mut selected = 0;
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
            let ranges = chunk_ranges(b.len(), opts.indices)?;
            let started = Instant::now();
            let mut total_rows = 0u64;
            let mut chunks = 0u64;
            let mut numbers = 0u64;
            let mut errors = 0u64;
            let mut faults = 0u64;
            let mut other = 0u64;

            if let Some(w) = file_out.as_mut() {
                writeln!(w, "# {} {} run_id={}", b.name, call.function, call.run_id)
                    .map_err(|e| e.to_string())?;
                writeln!(
                    w,
                    "# class {class} host_key {}",
                    host.as_ref().map_or("-".to_owned(), |h| h.host_key())
                )
                .map_err(|e| e.to_string())?;
            }

            for (chunk_num, range) in ranges {
                chunks += 1;
                let (summary, _) = runner.run(&engine_bin, &b.name, c, range.clone(), false)?;
                total_rows += range.end - range.start;
                numbers += summary.numbers;
                errors += summary.errors;
                other += summary.other;
                faults += summary.faults;
                if let Some(w) = file_out.as_mut() {
                    writeln!(
                        w,
                        "chunk {chunk_num} {} {}",
                        summary.arg_digest, summary.answer_digest
                    )
                    .map_err(|e| e.to_string())?;
                }
            }
            let elapsed = started.elapsed().as_secs_f64();
            let rps = total_rows as f64 / elapsed.max(f64::EPSILON);
            let rps_per_thread = rps / (opts.threads as f64);
            writeln!(
                out,
                "{} {} class={class} rows={total_rows} chunks={chunks} threads={} seconds={elapsed:.3} rows_per_second={rps:.0} per_thread={rps_per_thread:.0} numbers={numbers} errors={errors} other={other} faults={faults}",
                b.name,
                call.function,
                opts.threads
            )
            .map_err(|e| e.to_string())?;
        }
    }
    if let Some(mut w) = file_out {
        w.flush().map_err(|e| e.to_string())?;
    }
    if selected == 0 {
        return Err("no recipe call matches the selection".into());
    }
    Ok(())
}

struct DiffOptions<'a> {
    batch: Option<&'a str>,
    function: Option<&'a str>,
    indices: Option<(u64, u64)>,
    threads: usize,
    chunk_timeout: u64,
    before: EngineSpec,
    after: EngineSpec,
    work_dir: PathBuf,
    out_path: Option<PathBuf>,
    limit: usize,
    ask_dir: Option<&'a Path>,
    endpoint: Option<&'a Path>,
}

impl<'a> DiffOptions<'a> {
    fn parse(args: &'a [String]) -> Result<Self, String> {
        let mut profile = String::from("current");
        let mut before = EngineSpec::default();
        let mut after = EngineSpec::default();
        let mut batch = None;
        let mut function = None;
        let mut indices = None;
        let mut threads = 8usize;
        let mut chunk_timeout = 60u64;
        let mut work_dir = PathBuf::from("target/batch-workers");
        let mut out_path = None;
        let mut limit = 20usize;
        let mut ask_dir = None;
        let mut endpoint = None;

        let mut it = args.iter().map(String::as_str);
        while let Some(flag) = it.next() {
            match flag {
                "--batch" => batch = Some(it.next().ok_or("--batch needs a name")?),
                "--func" => function = Some(it.next().ok_or("--func needs a function")?),
                "--index" => {
                    indices = Some(parse_index_range(it.next().ok_or("--index needs A..B")?)?)
                }
                "--threads" => {
                    threads = it
                        .next()
                        .ok_or("--threads needs a positive integer")?
                        .parse::<usize>()
                        .ok()
                        .filter(|&n| (1..=MAX_THREADS).contains(&n))
                        .ok_or_else(|| format!("--threads must be 1..={MAX_THREADS}"))?;
                }
                "--chunk-timeout" => {
                    chunk_timeout = it
                        .next()
                        .ok_or("--chunk-timeout needs seconds")?
                        .parse::<u64>()
                        .ok()
                        .filter(|&n| n > 0)
                        .ok_or("--chunk-timeout needs positive seconds")?;
                }
                "--before-rev" => {
                    before.rev = Some(it.next().ok_or("--before-rev needs a commit")?.to_owned())
                }
                "--after-rev" => {
                    after.rev = Some(it.next().ok_or("--after-rev needs a commit")?.to_owned())
                }
                "--before-bin" => {
                    before.bin = Some(PathBuf::from(it.next().ok_or("--before-bin needs a path")?))
                }
                "--after-bin" => {
                    after.bin = Some(PathBuf::from(it.next().ok_or("--after-bin needs a path")?))
                }
                "--before-soft-x87" => before.soft_x87 = true,
                "--after-soft-x87" => after.soft_x87 = true,
                "--profile" => {
                    profile = it
                        .next()
                        .ok_or("--profile needs dev|release|perf")?
                        .to_owned()
                }
                "--work-dir" => {
                    work_dir = PathBuf::from(it.next().ok_or("--work-dir needs a directory")?)
                }
                "--out" => out_path = Some(PathBuf::from(it.next().ok_or("--out needs a path")?)),
                "--ask" => {
                    ask_dir = Some(Path::new(
                        it.next().ok_or("--ask needs an evidence directory")?,
                    ))
                }
                "--endpoint" => {
                    endpoint = Some(Path::new(it.next().ok_or("--endpoint needs a path")?))
                }
                "--limit" => {
                    limit = it
                        .next()
                        .ok_or("--limit needs a number")?
                        .parse::<usize>()
                        .map_err(|_| "--limit needs an unsigned integer")?;
                }
                _ => return Err(format!("unknown option {flag}\n{USAGE}")),
            }
        }
        if ask_dir.is_some()
            && (batch.is_none()
                || function.is_none_or(|name| !name.eq_ignore_ascii_case("BINOM.DIST")))
        {
            return Err("--ask requires --batch and --func BINOM.DIST".into());
        }
        if endpoint.is_some() && ask_dir.is_none() {
            return Err("--endpoint is used with --ask".into());
        }
        let effective_profile = if profile == "current"
            && (before.rev.is_some() || after.rev.is_some() || before.soft_x87 || after.soft_x87)
        {
            "release".to_owned()
        } else {
            profile
        };
        before.profile = effective_profile.clone();
        after.profile = effective_profile;

        Ok(Self {
            batch,
            function,
            indices,
            threads,
            chunk_timeout,
            before,
            after,
            work_dir,
            out_path,
            limit,
            ask_dir,
            endpoint,
        })
    }
}

fn diff_command(
    recipe_text: &str,
    batches: &[Batch],
    opts: &DiffOptions<'_>,
    out: &mut impl Write,
) -> Result<(), String> {
    let root = std::env::current_dir().map_err(|e| e.to_string())?;
    let scratch = ScratchDir::new(&opts.work_dir)?;
    let recipe = scratch.0.join("recipe.gen");
    fs::write(&recipe, recipe_text).map_err(|e| e.to_string())?;
    let before_bin = resolve_engine_binary(&root, &opts.before, &scratch.0)?;
    let after_bin = resolve_engine_binary(&root, &opts.after, &scratch.0)?;
    let host = crate::platform::Fingerprint::of_host();
    let before_class = opts.before.platform_class(host.as_ref());
    let after_class = opts.after.platform_class(host.as_ref());
    let runner = ChunkRunner {
        scratch: &scratch.0,
        recipe: &recipe,
        threads: opts.threads,
        timeout: Duration::from_secs(opts.chunk_timeout),
    };

    let mut jsonl_out = match &opts.out_path {
        Some(p) => {
            if let Some(parent) = p.parent().filter(|d| !d.as_os_str().is_empty()) {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            Some(BufWriter::new(
                fs::File::create(p).map_err(|e| format!("{}: {e}", p.display()))?,
            ))
        }
        None => None,
    };

    let mut selected = 0;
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
            let ranges = chunk_ranges(b.len(), opts.indices)?;
            let started = Instant::now();
            let mut total_rows = 0u64;
            let mut chunks = 0u64;
            let mut changed_chunks = 0u64;
            let mut differ = 0u64;
            let mut by_severity: BTreeMap<&'static str, u64> = BTreeMap::new();
            let mut printed = 0usize;
            let mut asker = None;

            for (chunk_num, range) in ranges {
                chunks += 1;
                let (sum_before, _) = runner.run(&before_bin, &b.name, c, range.clone(), false)?;
                let (sum_after, _) = runner.run(&after_bin, &b.name, c, range.clone(), false)?;
                if sum_before.arg_digest != sum_after.arg_digest {
                    return Err(format!(
                        "{} {} chunk {chunk_num}: argument digest mismatch ({} vs {})",
                        b.name, call.function, sum_before.arg_digest, sum_after.arg_digest
                    ));
                }
                total_rows += range.end - range.start;
                if sum_before.answer_digest == sum_after.answer_digest {
                    continue;
                }
                changed_chunks += 1;
                let (expanded_before, tokens_before) =
                    runner.run(&before_bin, &b.name, c, range.clone(), true)?;
                let (expanded_after, tokens_after) =
                    runner.run(&after_bin, &b.name, c, range.clone(), true)?;
                if sum_before != expanded_before || sum_after != expanded_after {
                    return Err(format!(
                        "{} {} chunk {chunk_num}: worker changed on replay",
                        b.name, call.function
                    ));
                }
                let mut changed = Vec::new();
                for (offset, (tb, ta)) in tokens_before.iter().zip(tokens_after.iter()).enumerate()
                {
                    let Some((sev, ulp)) = ValueToken::judge_same_host(tb, ta) else {
                        continue;
                    };
                    differ += 1;
                    *by_severity.entry(sev.name()).or_insert(0) += 1;
                    let idx = range.start + offset as u64;
                    if opts.ask_dir.is_some() {
                        changed.push(excel::ChangedCall {
                            index: idx,
                            before: tb.clone(),
                            after: ta.clone(),
                        });
                    }
                    let args_tokens: Vec<String> = b
                        .at(idx, c)?
                        .iter()
                        .map(|a| ValueToken::from_generator_arg(a).1.encode())
                        .collect();
                    let before_enc = tb.encode();
                    let after_enc = ta.encode();
                    if let Some(w) = jsonl_out.as_mut() {
                        let rec = json!({
                            "batch": b.name,
                            "function": call.function,
                            "run_id": call.run_id,
                            "locator": format!("gb:{}:{idx}", call.run_id),
                            "chunk": chunk_num,
                            "index": idx,
                            "args": args_tokens,
                            "before": before_enc,
                            "after": after_enc,
                            "severity": sev.name(),
                            "ulp": ulp,
                        });
                        writeln!(w, "{rec}").map_err(|e| e.to_string())?;
                    }
                    if printed < opts.limit {
                        printed += 1;
                        writeln!(
                            out,
                            "  diff index={idx} chunk={chunk_num} severity={} ulp={:?} before={before_enc} after={after_enc} args={:?}",
                            sev.name(),
                            ulp,
                            args_tokens
                        )
                        .map_err(|e| e.to_string())?;
                    }
                }
                if let Some(dir) = opts.ask_dir
                    && !changed.is_empty()
                {
                    if asker.is_none() {
                        asker = Some(excel::AskChanged::new(b, c, dir, opts.endpoint)?);
                    }
                    if let Some(asker) = &mut asker {
                        asker.ask(b, c, &changed)?;
                    }
                }
            }
            if let Some(asker) = &asker {
                asker.summarize(differ, out)?;
            }
            let elapsed = started.elapsed().as_secs_f64();
            writeln!(
                out,
                "{} {} before_class={before_class} after_class={after_class} rows={total_rows} chunks={chunks} changed_chunks={changed_chunks} differ={differ} classes={by_severity:?} seconds={elapsed:.3}",
                b.name,
                call.function,
            )
            .map_err(|e| e.to_string())?;
        }
    }
    if let Some(mut w) = jsonl_out {
        w.flush().map_err(|e| e.to_string())?;
    }
    if selected == 0 {
        return Err("no recipe call matches the selection".into());
    }
    Ok(())
}

fn command(args: &[String]) -> Result<(), String> {
    let Some((mode, rest)) = args.split_first() else {
        return Err(USAGE.into());
    };
    if mode == "__eval_chunk" {
        return eval_chunk_worker(rest);
    }
    let Some((path, flags)) = rest.split_first() else {
        return Err(USAGE.into());
    };
    let text = fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    let batches = generator::parse(&text).map_err(|e| format!("{path}: {e}"))?;
    let stdout = io::stdout();
    let mut out = BufWriter::new(stdout.lock());
    let result = match mode.as_str() {
        "expand" => {
            let opts = ExpandOptions::parse(flags)?;
            expand(&batches, &opts, &mut out)
        }
        "run" => excel::run(&text, &batches, flags, &mut out),
        "eval" => {
            let opts = EvalOptions::parse(flags)?;
            eval_command(&text, &batches, &opts, &mut out)
        }
        "diff" => {
            let opts = DiffOptions::parse(flags)?;
            diff_command(&text, &batches, &opts, &mut out)
        }
        _ => Err(USAGE.into()),
    };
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
    use super::super::batch_worker::evaluate_range_in_process;
    use super::*;

    #[test]
    fn check_accepts_exhaustive_repeats_and_reports_both_counts() {
        let batches = generator::parse(
            "gen 1\nbatch check\nclaim exhaustive\ncall F(a)\na = list 0 1 0\nspace a",
        )
        .unwrap();
        let mut output = Vec::new();
        expand(
            &batches,
            &ExpandOptions {
                check: true,
                ..ExpandOptions::default()
            },
            &mut output,
        )
        .unwrap();
        assert!(
            String::from_utf8(output)
                .unwrap()
                .contains("distinct=2 rows=3")
        );
    }

    /// PF.3: each engine of a batch report names its platform class: the harness's own CalcFunc,
    /// a standalone build (with `soft-x87` the software AMD model), or unknown when prebuilt.
    #[test]
    fn engines_name_their_platform_class() {
        let host = crate::platform::Fingerprint::from_parts(
            "GenuineIntel",
            0x000306c1,
            "b",
            "-",
            "0x1",
            "linux",
        );
        let current = EngineSpec::default();
        let soft = EngineSpec {
            soft_x87: true,
            ..EngineSpec::default()
        };
        let old = EngineSpec {
            rev: Some("HEAD~1".into()),
            ..EngineSpec::default()
        };
        let prebuilt = EngineSpec {
            bin: Some(PathBuf::from("engine")),
            ..EngineSpec::default()
        };
        assert_eq!(current.backend(), Some(calc_func::x87_backend_name()));
        assert_eq!(soft.platform_class(Some(&host)), "soft-amd");
        assert_eq!(prebuilt.platform_class(Some(&host)), "unknown");
        #[cfg(target_arch = "x86_64")]
        {
            assert_eq!(current.platform_class(Some(&host)), "hard/INTEL-6-60");
            assert_eq!(old.platform_class(Some(&host)), "hard/INTEL-6-60");
        }
        #[cfg(not(target_arch = "x86_64"))]
        assert_eq!(old.platform_class(Some(&host)), "soft-amd");
    }

    #[test]
    fn in_process_chunk_eval_preserves_utf16_and_error_identities() {
        let src = r#"gen 1
batch test/eval
claim exhaustive: scalar, error, and lone-surrogate text through direct witness route
call IF(cond, yes, no)
cond = list TRUE FALSE
yes  = list "\uD800ok" #NUM!
no   = list 0.5 blank
space cond * yes * no"#;
        let batches = generator::parse(src).unwrap();
        let res = evaluate_range_in_process(&batches[0], 0, 0..batches[0].len(), 2).unwrap();
        assert_eq!(res.tokens.len(), 8);
        assert_eq!(res.summary.arg_digest.len(), 64);
        assert_eq!(res.summary.answer_digest.len(), 64);
        assert_eq!(res.tokens[0].encode(), "t:d800006f006b");
        assert_eq!(res.tokens[2].encode(), "e:num");
        assert_eq!(res.tokens[5].encode(), "n:0000000000000000");
    }

    #[test]
    fn worker_output_checks_counts_tokens_and_digest() {
        let arg = "a".repeat(64);
        let encoded_answer = "n:3ff0000000000000";
        let mut digest = AnswerDigestHasher::new(&arg);
        digest.push_token_str(encoded_answer);
        let answer = digest.finish_hex();
        let header = format!("META\t{arg}\t{answer}\t1\t0\t0\t0\n");
        let record = format!("{header}{encoded_answer}\n");
        assert!(parse_worker_output(record.as_bytes(), 1, true).is_ok());
        assert!(parse_worker_output(header.as_bytes(), 1, false).is_ok());
        assert!(parse_worker_output(header.as_bytes(), 2, false).is_err());
        assert!(parse_worker_output(header.as_bytes(), 1, true).is_err());
        assert!(parse_worker_output(record.as_bytes(), 1, false).is_err());
        let changed = record.replace(encoded_answer, "n:3ff0000000000001");
        assert!(parse_worker_output(changed.as_bytes(), 1, true).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn watched_chunk_ends_a_stalled_worker() {
        use std::os::unix::fs::PermissionsExt;
        let scratch = ScratchDir::new(&std::env::temp_dir()).unwrap();
        let stall = scratch.0.join("stall");
        fs::write(&stall, "#!/bin/sh\nexec sleep 10\n").unwrap();
        fs::set_permissions(&stall, fs::Permissions::from_mode(0o700)).unwrap();
        let runner = ChunkRunner {
            scratch: &scratch.0,
            recipe: Path::new("unused"),
            threads: 1,
            timeout: Duration::from_millis(50),
        };
        let error = runner
            .run(&stall, "test/stall", 0, 0..1, false)
            .unwrap_err();
        assert!(error.contains("timed out"), "{error}");
    }
}
