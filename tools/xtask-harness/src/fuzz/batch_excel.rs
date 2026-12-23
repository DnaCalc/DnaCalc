//! Checked Touchstone evidence for numeric batches (number and logical arguments, number and
//! error answers), first run for the BINOM.DIST pilot.

use crate::fuzz::oracle::{connect_client, echo_matches_arg};
use calc_verdict::batch::{AnswerDigestHasher, ArgDigestHasher, CHUNK_ROWS, ValueToken};
use calc_verdict::generator::{Argument, Batch};
use calc_verdict::sha256_hex;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::io::{self, Write};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use std::{fs, process::Command};
use touchstone_client::{Answer, Arg, Client, Order, Priority, Reply, Request};

use super::{ChunkRunner, EngineSpec, ScratchDir, chunk_ranges, resolve_engine_binary, run_output};

const MANIFEST_HEADER: &str = "manifest dnacalc-batch-manifest/1";
const EXCEL_VISIT_SECONDS: u64 = 60;

fn excel_key(env: &Value) -> Result<String, String> {
    if env["engine"] != "excel" {
        return Err("answer environment is not Excel".into());
    }
    let mut key = BTreeMap::new();
    for (name, check) in [
        ("file_version", Value::is_string as fn(&Value) -> bool),
        ("machine", Value::is_string),
        ("cpu_id", Value::is_string),
        ("os", Value::is_string),
        ("compatibility_version", Value::is_i64),
        ("precision_as_displayed", Value::is_boolean),
        ("calculation", Value::is_i64),
        ("iteration", Value::is_boolean),
        ("max_iterations", Value::is_i64),
        ("max_change", |value| {
            value.as_str().is_some_and(|s| is_hex(s, 16))
        }),
        ("date1904", Value::is_boolean),
        ("use_system_separators", Value::is_boolean),
        ("decimal_separator", Value::is_string),
        ("thousands_separator", Value::is_string),
    ] {
        let value = env
            .get(name)
            .ok_or_else(|| format!("Excel environment has no {name} observation"))?;
        if !check(value) {
            return Err(format!("Excel environment has invalid {name}"));
        }
        key.insert(name, value.clone());
    }
    // The workers stopped reporting add-in lists (Excel 16.0.20625.20142 onward). A missing list
    // is keyed as unobserved: distinct from an observed empty or null list, never refused.
    for name in ["addins_open", "addins_installed"] {
        let Some(value) = env.get(name) else {
            key.insert(name, json!({"unobserved": true}));
            continue;
        };
        let normalized = if value.is_null() {
            Value::Null
        } else {
            let mut names = value
                .as_array()
                .and_then(|values| values.iter().map(Value::as_str).collect::<Option<Vec<_>>>())
                .ok_or_else(|| format!("Excel environment has invalid {name}"))?;
            names.sort_unstable();
            names.dedup();
            json!(names)
        };
        key.insert(name, normalized);
    }
    for name in ["user_culture", "international"] {
        key.insert(
            name,
            env.get(name)
                .cloned()
                .unwrap_or_else(|| json!({"unavailable":true})),
        );
    }
    serde_json::to_vec(&key)
        .map(|bytes| sha256_hex(&bytes))
        .map_err(|error| error.to_string())
}

fn is_hex(value: &str, width: usize) -> bool {
    value.len() == width
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn check_reply(
    reply: &Reply,
    sent: &[Vec<Arg>],
    order: Order,
    expected_key: Option<&str>,
) -> Result<(String, Vec<ValueToken>), String> {
    if reply.request_id.is_empty() || reply.pieces.is_empty() || reply.rows.len() != sent.len() {
        return Err("partial Excel reply".into());
    }
    let keys: BTreeMap<_, _> = reply
        .envs
        .iter()
        .map(|(id, env)| Ok((id.as_str(), excel_key(env)?)))
        .collect::<Result<_, String>>()?;
    let Some(key) = keys.values().next() else {
        return Err("missing Excel environment".into());
    };
    if !keys.values().all(|candidate| candidate == key)
        || expected_key.is_some_and(|expected| expected != key)
    {
        return Err("Excel settings key changed".into());
    }
    if reply.env_by_row.len() != sent.len()
        || !reply
            .env_by_row
            .iter()
            .all(|id| id.as_deref().is_some_and(|id| keys.contains_key(id)))
    {
        return Err("missing Excel environment for a row".into());
    }
    let mut covered = 0usize;
    for piece in &reply.pieces {
        if piece.sequence.is_none()
            || piece.worker.as_deref().is_none_or(str::is_empty)
            || piece.batch.is_none()
            || piece
                .env_id
                .as_deref()
                .is_none_or(|id| !keys.contains_key(id))
            || (order == Order::Serial && piece.order != Some(Order::Serial))
        {
            return Err("incomplete Excel answer piece provenance".into());
        }
        covered = covered
            .checked_add(piece.calls)
            .ok_or("invalid piece call count")?;
    }
    if covered != sent.len() {
        return Err("Excel pieces do not cover the request exactly".into());
    }
    let echoes = reply
        .inputs
        .as_ref()
        .ok_or("Excel did not echo the inputs")?;
    if echoes.len() != sent.len() {
        return Err("partial Excel input readback".into());
    }
    let tokens = sent
        .iter()
        .zip(echoes)
        .zip(&reply.rows)
        .enumerate()
        .map(|(offset, ((args, echoed), answer))| {
            if args.len() != echoed.len()
                || !args
                    .iter()
                    .zip(echoed)
                    .all(|(arg, value)| echo_matches_arg(arg, value))
            {
                return Err(format!("Excel changed input bits at offset {offset}"));
            }
            match answer {
                Answer::Number(bits) => Ok(ValueToken::Number(*bits)),
                Answer::Error(code) => Ok(ValueToken::from_excel_error(code)),
                answer => Err(format!(
                    "batch runs read number and error answers only; offset {offset}: {answer:?}"
                )),
            }
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok((key.clone(), tokens))
}

struct Listed {
    reasked: bool,
    token: ValueToken,
}

struct Chunk {
    arg_digest: String,
    answer_digest: String,
    listed: BTreeMap<usize, Listed>,
}

impl Chunk {
    fn verify(&self, arg_digest: &str, engine: &[ValueToken]) -> Result<(usize, usize), String> {
        if self.arg_digest != arg_digest {
            return Err("stored argument digest differs from the current recipe".into());
        }
        if self
            .listed
            .keys()
            .next_back()
            .is_some_and(|&offset| offset >= engine.len())
        {
            return Err("listed offset exceeds evaluated chunk".into());
        }
        let mut hasher = AnswerDigestHasher::new(arg_digest);
        let mut differing = 0;
        let mut num_errors = 0;
        let num_error = ValueToken::from_excel_error("#NUM!");
        for (offset, actual) in engine.iter().enumerate() {
            let token = self.listed.get(&offset).map_or(actual, |listed| {
                differing += usize::from(listed.token != *actual);
                &listed.token
            });
            num_errors += usize::from(*token == num_error);
            hasher.push_token(token);
        }
        if hasher.finish_hex() != self.answer_digest {
            return Err(
                "stored answer digest differs after substituting the listed readings".into(),
            );
        }
        Ok((differing, num_errors))
    }
}

struct Manifest {
    key: Option<String>,
    chunks: BTreeMap<u64, Chunk>,
}

impl Manifest {
    fn empty() -> Self {
        Self {
            key: None,
            chunks: BTreeMap::new(),
        }
    }

    fn load(path: &Path, rows: u64) -> Result<Self, String> {
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Self::empty()),
            Err(error) => return Err(format!("{}: {error}", path.display())),
        };
        if !text.ends_with('\n') {
            return Err("incomplete Excel manifest".into());
        }
        let mut lines = text.lines();
        if lines.next() != Some(MANIFEST_HEADER) {
            return Err("invalid Excel manifest header".into());
        }
        let key = lines
            .next()
            .and_then(|line| line.strip_prefix("excel "))
            .filter(|key| is_hex(key, 64))
            .ok_or("invalid Excel manifest key")?;
        let mut manifest = Self {
            key: Some(key.into()),
            chunks: BTreeMap::new(),
        };
        for line in lines {
            let fields: Vec<_> = line.split(' ').collect();
            match fields.as_slice() {
                ["chunk", n, args, answer] if is_hex(args, 64) && is_hex(answer, 64) => {
                    let n = n.parse::<u64>().map_err(|_| "invalid chunk number")?;
                    if n >= rows.div_ceil(CHUNK_ROWS) {
                        return Err(format!("chunk {n} exceeds recipe length"));
                    }
                    if manifest
                        .chunks
                        .insert(
                            n,
                            Chunk {
                                arg_digest: (*args).into(),
                                answer_digest: (*answer).into(),
                                listed: BTreeMap::new(),
                            },
                        )
                        .is_some()
                    {
                        return Err(format!("duplicate Excel chunk {n}"));
                    }
                }
                ["listed", n, args, offset, flag, token] => {
                    let n = n
                        .parse::<u64>()
                        .map_err(|_| "invalid listed chunk number")?;
                    let chunk = manifest.chunks.get_mut(&n).ok_or("orphan listed reading")?;
                    let offset = offset
                        .parse::<usize>()
                        .map_err(|_| "invalid listed offset")?;
                    let count = (rows - n * CHUNK_ROWS).min(CHUNK_ROWS) as usize;
                    if offset >= count || chunk.arg_digest != *args {
                        return Err("invalid listed scope".into());
                    }
                    let reasked = match *flag {
                        "0" => false,
                        "1" => true,
                        _ => return Err("invalid confirmation flag".into()),
                    };
                    let token = ValueToken::decode(token).map_err(|err| err.to_string())?;
                    if !matches!(
                        token,
                        ValueToken::Number(_)
                            | ValueToken::Error(_)
                            | ValueToken::TransportError(_)
                    ) {
                        return Err("invalid listed Excel value".into());
                    }
                    if chunk
                        .listed
                        .insert(offset, Listed { reasked, token })
                        .is_some()
                    {
                        return Err("duplicate listed reading".into());
                    }
                }
                _ => return Err(format!("invalid Excel manifest record {line:?}")),
            }
        }
        if manifest.chunks.is_empty() {
            return Err("Excel manifest has no completed chunks".into());
        }
        Ok(manifest)
    }

    fn add_chunk(
        &mut self,
        n: u64,
        key: &str,
        arg_digest: &str,
        engine: &[ValueToken],
        excel: &[ValueToken],
    ) -> Result<(), String> {
        if self.chunks.contains_key(&n) || self.key.as_deref().is_some_and(|current| current != key)
        {
            return Err(format!(
                "chunk {n}: repeated chunk or changed Excel settings key"
            ));
        }
        if !is_hex(key, 64) || !is_hex(arg_digest, 64) {
            return Err("invalid Excel key or argument digest".into());
        }
        if engine.is_empty() || engine.len() != excel.len() {
            return Err(format!("chunk {n}: incomplete engine or Excel readings"));
        }
        let mut hasher = AnswerDigestHasher::new(arg_digest);
        let mut listed = BTreeMap::new();
        for (offset, (engine, excel)) in engine.iter().zip(excel).enumerate() {
            hasher.push_token(excel);
            if engine != excel {
                listed.insert(
                    offset,
                    Listed {
                        reasked: false,
                        token: excel.clone(),
                    },
                );
            }
        }
        let chunk = Chunk {
            arg_digest: arg_digest.into(),
            answer_digest: hasher.finish_hex(),
            listed,
        };
        chunk.verify(arg_digest, engine)?;
        self.chunks.insert(n, chunk);
        self.key.get_or_insert_with(|| key.into());
        Ok(())
    }

    fn save(&self, path: &Path) -> Result<(), String> {
        let parent = path.parent().ok_or("manifest has no parent directory")?;
        let scratch = ScratchDir::new(parent)?;
        let pending = scratch.0.join("manifest.tmp");
        let file = fs::File::create(&pending).map_err(|error| error.to_string())?;
        let mut writer = io::BufWriter::new(file);
        let key = self.key.as_deref().ok_or("no Excel settings key")?;
        writeln!(writer, "{MANIFEST_HEADER}\nexcel {key}").map_err(|error| error.to_string())?;
        for (n, chunk) in &self.chunks {
            let args = &chunk.arg_digest;
            writeln!(writer, "chunk {n} {args} {}", chunk.answer_digest)
                .map_err(|error| error.to_string())?;
            for (offset, listed) in &chunk.listed {
                writeln!(
                    writer,
                    "listed {n} {args} {offset} {} {}",
                    u8::from(listed.reasked),
                    listed.token
                )
                .map_err(|error| error.to_string())?;
            }
        }
        writer
            .flush()
            .and_then(|()| writer.get_ref().sync_all())
            .and_then(|()| fs::rename(&pending, path))
            .map_err(|error| format!("{}: {error}", path.display()))
    }
}

fn evidence_dir(path: &Path) -> Result<PathBuf, String> {
    let workspace = run_output(Command::new("git").args(["rev-parse", "--show-toplevel"]))?;
    let workspace = fs::canonicalize(workspace.trim()).map_err(|error| error.to_string())?;
    fs::create_dir_all(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let path = fs::canonicalize(path).map_err(|error| error.to_string())?;
    if path.starts_with(workspace) {
        return Err("batch capture and evidence directory must be outside the workspace".into());
    }
    Ok(path)
}

fn lock_runner(directory: &Path) -> Result<fs::File, String> {
    let lock = fs::OpenOptions::new()
        .write(true)
        .read(true)
        .create(true)
        .truncate(false)
        .open(directory.join(".runner.lock"))
        .map_err(|error| error.to_string())?;
    lock.try_lock()
        .map_err(|error| format!("batch capture runner lock: {error}"))?;
    Ok(lock)
}

#[derive(Default)]
struct RunOptions<'a> {
    batch: Option<&'a str>,
    function: Option<&'a str>,
    out_dir: Option<&'a Path>,
    endpoint: Option<&'a Path>,
    engine: Option<PathBuf>,
    max_chunks: Option<usize>,
    seconds: Option<u64>,
    verify_only: bool,
    status: bool,
}

impl<'a> RunOptions<'a> {
    fn parse(flags: &'a [String]) -> Result<Self, String> {
        let mut it = flags.iter().map(String::as_str);
        let mut opts = Self::default();
        while let Some(flag) = it.next() {
            if flag == "--verify-only" {
                opts.verify_only = true;
                continue;
            }
            if flag == "--status" {
                opts.status = true;
                continue;
            }
            let value = it.next().ok_or_else(|| format!("{flag} needs a value"))?;
            match flag {
                "--batch" => opts.batch = Some(value),
                "--func" => opts.function = Some(value),
                "--out-dir" => opts.out_dir = Some(Path::new(value)),
                "--endpoint" => opts.endpoint = Some(Path::new(value)),
                "--engine" => opts.engine = Some(PathBuf::from(value)),
                "--max-chunks" => {
                    opts.max_chunks = Some(value.parse().map_err(|_| "invalid max chunk count")?)
                }
                "--seconds" => {
                    opts.seconds = Some(value.parse().map_err(|_| "invalid Excel seconds")?)
                }
                _ => return Err(format!("unknown batch run option {flag}")),
            }
        }
        if opts.max_chunks == Some(0)
            || opts
                .seconds
                .is_some_and(|seconds| !(1..=EXCEL_VISIT_SECONDS).contains(&seconds))
        {
            return Err("max chunks must be positive and Excel seconds must be in 1..=60".into());
        }
        Ok(opts)
    }
}

fn numeric_arg(arg: &Argument) -> Result<Arg, String> {
    match arg {
        Argument::Number(bits) => Ok(Arg::Number(*bits)),
        Argument::Logical(value) => Ok(Arg::Boolean(*value)),
        _ => Err("batch runs take number and logical arguments only".into()),
    }
}

fn generated_rows(
    batch: &Batch,
    call: usize,
    range: Range<u64>,
) -> Result<(String, Vec<Vec<Arg>>), String> {
    let mut rows = Vec::with_capacity((range.end - range.start) as usize);
    let mut digest = ArgDigestHasher::new();
    batch.visit(range, call, |_, args| {
        digest.push_generator_row(args);
        rows.push(args.iter().map(numeric_arg).collect::<Result<_, _>>()?);
        Ok(())
    })?;
    Ok((digest.finish_hex(), rows))
}

struct ExcelVisit {
    client: Client,
    log: fs::File,
    run_id: String,
    commit: String,
    budget: f64,
    /// Excel seconds charged: the cost model's latency + per_row x rows once the ramp has measured
    /// it, the reply time before. Time spent waiting in the broker's queue is not charged.
    used: f64,
    key: Option<String>,
    /// The cost model from the ramp (seconds; seconds per row), `None` until measured.
    cost: Option<(f64, f64)>,
    /// Bulk or, for the ramp, interactive (its own worker: a ramp measures Excel, not the queue).
    priority: Priority,
}

/// Each request waits up to this long; the visit budget charges Excel's cost, not the wait.
const REQUEST_WAIT: Duration = Duration::from_secs(600);

impl ExcelVisit {
    fn remaining(&self) -> f64 {
        (self.budget - self.used).max(0.0)
    }

    fn ask(
        &mut self,
        function: &str,
        rows: Vec<Vec<Arg>>,
        order: Order,
        scope: Value,
    ) -> Result<(Vec<ValueToken>, f64), String> {
        if self.remaining() == 0.0 {
            return Err("Excel visit budget used".into());
        }
        let mut request = Request::new(function, rows);
        request.order = order;
        request.echo_inputs = true;
        request.priority = Some(self.priority);
        let sent = request.rows.clone();
        let started = Instant::now();
        let result = self
            .client
            .submit(request)
            .and_then(|handle| handle.wait_timeout(REQUEST_WAIT));
        let seconds = started.elapsed().as_secs_f64();
        let charged = match self.cost {
            Some((latency, per_row)) => (latency + per_row * sent.len() as f64).min(seconds),
            None => seconds,
        };
        self.used += charged;
        let seconds_since_epoch = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|err| err.to_string())?
            .as_secs();
        let mut record = json!({
            "run_id": self.run_id, "commit": self.commit, "function": function,
            "client_os": std::env::consts::OS, "client_arch": std::env::consts::ARCH,
            "client_host": std::env::var("HOSTNAME").or_else(|_| std::env::var("COMPUTERNAME")).ok(),
            "unix_time": seconds_since_epoch, "scope": scope, "calls": sent.len(), "seconds": seconds,
            "charged_seconds": charged, "priority": format!("{:?}", self.priority)
        });
        let checked = match result {
            Ok(reply) => {
                record["request_id"] = json!(reply.request_id);
                record["pieces"] = json!(reply.pieces.iter().map(|piece| json!({
                    "seq": piece.sequence, "worker": piece.worker, "b": piece.batch,
                    "env": piece.env_id, "order": piece.order.map(|order| format!("{order:?}")),
                    "calls": piece.calls
                })).collect::<Vec<_>>());
                record["envs"] = json!(reply.envs);
                check_reply(&reply, &sent, order, self.key.as_deref())
            }
            Err(error) => Err(error.to_string()),
        };
        match &checked {
            Ok((key, _)) => record["excel_key"] = json!(key),
            Err(error) => record["error"] = json!(error),
        }
        writeln!(self.log, "{record}")
            .and_then(|()| self.log.sync_data())
            .map_err(|error| format!("Excel evidence log: {error}"))?;
        let (key, tokens) = checked?;
        self.key = Some(key);
        Ok((tokens, seconds))
    }
}

/// The cost ramp: 64, 256, 1,024 and 4,096 rows spread over the batch, asked at interactive
/// priority, which has its own worker: bulk shares one worker while w1 is down, and 64 MROUND
/// rows that cost Excel 25 ms waited 22.6 s in its queue (coordinator, broker batch 22239). The
/// fastest of two replies at each size is kept; the cost model is fitted from the smallest and
/// largest sizes and charged from then on. Returns the size the first chunk's pieces start at.
fn ramp(
    visit: &mut ExcelVisit,
    batch: &Batch,
    call: usize,
    function: &str,
    out: &mut impl Write,
) -> Result<usize, String> {
    visit.priority = Priority::Interactive;
    let mut points: Vec<(usize, f64)> = Vec::new();
    for width in [64, 256, 1_024, 4_096].map(|size| size.min(batch.len() as usize)) {
        if width == 0
            || points
                .last()
                .is_some_and(|(previous, _)| *previous == width)
        {
            break;
        }
        let rows = (0..width)
            .map(|offset| {
                let index = (offset as u128 * batch.len() as u128 / width as u128) as u64;
                batch
                    .at(index, call)?
                    .iter()
                    .map(numeric_arg)
                    .collect::<Result<_, _>>()
            })
            .collect::<Result<Vec<_>, _>>()?;
        let mut fastest = f64::INFINITY;
        for attempt in 0..2 {
            let (_, elapsed) = visit.ask(
                function,
                rows.clone(),
                Order::Any,
                json!({"ramp_rows": width, "attempt": attempt}),
            )?;
            writeln!(
                out,
                "ramp rows={width} attempt={attempt} seconds={elapsed:.3}"
            )
            .map_err(|error| error.to_string())?;
            fastest = fastest.min(elapsed);
            if fastest < 1.0 {
                break;
            }
        }
        points.push((width, fastest));
        if fastest >= 4.0 {
            break;
        }
    }
    visit.priority = Priority::Bulk;
    let (&(small, t_small), &(large, t_large)) = match (points.first(), points.last()) {
        (Some(first), Some(last)) => (first, last),
        _ => return Err("recipe has no rows for an Excel cost ramp".into()),
    };
    let per_row = if large > small {
        ((t_large - t_small) / (large - small) as f64).max(1e-6)
    } else {
        (t_small / small as f64).max(1e-6)
    };
    let latency = (t_small - per_row * small as f64).max(0.0);
    visit.cost = Some((latency, per_row));
    writeln!(out, "cost latency={latency:.3} per_row={per_row:.7}")
        .map_err(|error| error.to_string())?;
    Ok(large.max(1_024))
}

/// One chunk asked in pieces that start at `size`, grow by four while a piece answers within 2 s
/// and halve past 8 s, so a slow start costs time and not the visit. Every piece is checked
/// against its own rows; the chunk's tokens are the pieces' tokens in order.
fn ask_in_pieces(
    visit: &mut ExcelVisit,
    function: &str,
    rows: Vec<Vec<Arg>>,
    scope: &Value,
    size: &mut usize,
    out: &mut impl Write,
) -> Result<(Vec<ValueToken>, f64), String> {
    let mut tokens = Vec::with_capacity(rows.len());
    let mut seconds = 0.0;
    let mut offset = 0usize;
    while offset < rows.len() {
        let take = (*size).max(64).min(rows.len() - offset);
        let piece = rows[offset..offset + take].to_vec();
        let (piece_tokens, elapsed) = visit.ask(
            function,
            piece,
            Order::Any,
            json!({"chunk": scope, "piece_offset": offset, "piece_rows": take}),
        )?;
        tokens.extend(piece_tokens);
        seconds += elapsed;
        offset += take;
        writeln!(out, "  piece rows={take} seconds={elapsed:.3}")
            .map_err(|error| error.to_string())?;
        if elapsed < 2.0 {
            *size = (take * 4).min(CHUNK_ROWS as usize);
        } else if elapsed > 8.0 {
            *size = (take / 2).max(256);
        }
    }
    Ok((tokens, seconds))
}

pub(super) fn run(
    recipe: &str,
    batches: &[Batch],
    flags: &[String],
    out: &mut impl Write,
) -> Result<(), String> {
    let opts = RunOptions::parse(flags)?;
    let name = opts.batch.ok_or("batch run requires --batch")?;
    let function = opts.function.ok_or("batch run requires --func")?;
    let batch = batches
        .iter()
        .find(|batch| batch.name == name)
        .ok_or("unknown batch name")?;
    let (call_index, call) = batch
        .calls
        .iter()
        .enumerate()
        .find(|(_, call)| call.function.eq_ignore_ascii_case(function))
        .ok_or("unknown function in batch")?;
    let out_dir = opts.out_dir.ok_or("batch run requires --out-dir")?;
    let root = std::env::current_dir().map_err(|error| error.to_string())?;
    let out_dir = evidence_dir(out_dir)?;
    let manifest_path = out_dir.join(format!("{}.manifest", call.run_id));
    let _lock = if opts.verify_only {
        None
    } else {
        Some(lock_runner(&out_dir)?)
    };
    let mut manifest = Manifest::load(&manifest_path, batch.len())?;
    if opts.verify_only && manifest.chunks.is_empty() {
        return Err(format!("no capture at {}", manifest_path.display()));
    }
    let scratch = ScratchDir::new(&out_dir)?;
    let recipe_path = scratch.0.join("recipe.gen");
    fs::write(&recipe_path, recipe).map_err(|error| error.to_string())?;
    let engine = resolve_engine_binary(
        &root,
        &EngineSpec {
            bin: opts.engine.clone(),
            ..EngineSpec::default()
        },
        &scratch.0,
    )?;
    let runner = ChunkRunner {
        scratch: &scratch.0,
        recipe: &recipe_path,
        threads: 1,
        timeout: Duration::from_secs(60),
    };

    let mut verified_rows = 0;
    let mut differing = 0;
    let mut num_errors = 0;
    for (chunk, range) in chunk_ranges(batch.len(), None)? {
        if let Some(evidence) = manifest.chunks.get(&chunk) {
            let (summary, tokens) =
                runner.run(&engine, &batch.name, call_index, range.clone(), true)?;
            let (chunk_differences, chunk_errors) =
                evidence
                    .verify(&summary.arg_digest, &tokens)
                    .map_err(|error| format!("chunk {chunk}: {error}"))?;
            differing += chunk_differences;
            num_errors += chunk_errors;
            verified_rows += range.end - range.start;
        }
    }
    if opts.verify_only || verified_rows == batch.len() {
        writeln!(out, "verified rows={verified_rows}/{} chunks={} differences={differing} num_errors={num_errors}",
            batch.len(), manifest.chunks.len()).map_err(|error| error.to_string())?;
        if opts.status {
            write_status_line(&root, batch, call_index, &manifest, opts.engine, out)?;
        }
        return Ok(());
    }
    if opts.status {
        return Err(
            "--status needs --verify-only: a line is written from a verified capture".into(),
        );
    }

    let commit = run_output(Command::new("git").args(["rev-parse", "HEAD"]))?
        .trim()
        .to_owned();
    let mut visit = ExcelVisit {
        client: connect_client(opts.endpoint)?,
        log: fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(out_dir.join("runs.jsonl"))
            .map_err(|error| error.to_string())?,
        run_id: call.run_id.clone(),
        commit,
        budget: opts.seconds.unwrap_or(EXCEL_VISIT_SECONDS) as f64,
        used: 0.0,
        key: manifest.key.clone(),
        cost: None,
        priority: Priority::Bulk,
    };
    let mut piece_size = ramp(&mut visit, batch, call_index, &call.function, out)?;
    // The visit stops when the cost model's charge for the next chunk no longer fits.
    let estimate = visit.cost.map_or(f64::INFINITY, |(latency, per_row)| {
        latency + per_row * CHUNK_ROWS.min(batch.len()) as f64
    });
    let mut captured = 0;
    for (chunk, range) in chunk_ranges(batch.len(), None)? {
        if manifest.chunks.contains_key(&chunk) {
            continue;
        }
        if estimate >= visit.remaining() || opts.max_chunks.is_some_and(|max| captured >= max) {
            break;
        }
        let (arg_digest, rows) = generated_rows(batch, call_index, range.clone())?;
        let (summary, engine_tokens) =
            runner.run(&engine, &batch.name, call_index, range.clone(), true)?;
        if summary.arg_digest != arg_digest {
            return Err(format!(
                "chunk {chunk}: watched engine used different arguments"
            ));
        }
        let (excel_tokens, duration) = ask_in_pieces(
            &mut visit,
            &call.function,
            rows,
            &json!({
                "chunk": chunk, "start": range.start, "end": range.end, "arg_digest": arg_digest
            }),
            &mut piece_size,
            out,
        )?;
        let key = visit
            .key
            .as_deref()
            .ok_or("validated Excel reply omitted its settings key")?;
        manifest.add_chunk(chunk, key, &arg_digest, &engine_tokens, &excel_tokens)?;
        manifest.save(&manifest_path)?;
        let stored = &manifest.chunks[&chunk];
        differing += stored.listed.len();
        let num_error = ValueToken::from_excel_error("#NUM!");
        num_errors += excel_tokens
            .iter()
            .filter(|token| **token == num_error)
            .count();
        captured += 1;
        verified_rows += range.end - range.start;
        let _ = duration;
        writeln!(
            out,
            "chunk {chunk} rows={} differences={} seconds={duration:.3}",
            range.end - range.start,
            stored.listed.len()
        )
        .map_err(|error| error.to_string())?;
    }
    writeln!(out,
        "verified rows={verified_rows}/{} chunks={} differences={differing} num_errors={num_errors} new_chunks={captured} excel_seconds={:.3}",
        batch.len(), manifest.chunks.len(), visit.used).map_err(|error| error.to_string())?;
    Ok(())
}

/// Resolve the current `calc-func` git commit using the same convention as `witness.rs`.
fn current_calc_func_commit() -> String {
    let git = |args: &[&str]| {
        Command::new("git")
            .args(args)
            .env("GIT_TERMINAL_PROMPT", "0")
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
            .unwrap_or_default()
    };
    let head = git(&["rev-parse", "--short=10", "HEAD"]);
    if head.is_empty() {
        return "unknown".to_owned();
    }
    let dirty = !git(&[
        "status",
        "--porcelain",
        "--",
        "crates/calc-func",
        "crates/calc-value",
    ])
    .is_empty();
    if dirty {
        format!("{head}+changes")
    } else {
        head
    }
}

/// GB.8: the verified capture's line in crates/calc-func/batch-status.tsv, from a clean calc-func
/// checkout, with the engine's platform class on this host.
fn write_status_line(
    root: &Path,
    batch: &Batch,
    call_index: usize,
    manifest: &Manifest,
    engine: Option<PathBuf>,
    out: &mut impl Write,
) -> Result<(), String> {
    use crate::fuzz::batch_status::{BATCH_STATUS, BatchStatusLine, write};
    let commit = current_calc_func_commit();
    if commit == "unknown" || commit.ends_with("+changes") {
        return Err(format!(
            "{BATCH_STATUS} is written from a clean calc-func checkout (engine {commit})"
        ));
    }
    let class = EngineSpec {
        bin: engine,
        ..EngineSpec::default()
    }
    .platform_class(crate::platform::Fingerprint::of_host().as_ref());
    let listed: Vec<(u64, bool)> = manifest
        .chunks
        .iter()
        .flat_map(|(n, chunk)| {
            chunk
                .listed
                .iter()
                .map(move |(offset, listed)| (n * CHUNK_ROWS + *offset as u64, listed.reasked))
        })
        .collect();
    let line = BatchStatusLine::from_capture(
        batch,
        call_index,
        &listed,
        manifest.chunks.len() as u64,
        batch.len().div_ceil(CHUNK_ROWS),
        manifest.key.as_deref().ok_or("manifest has no Excel key")?,
        &class,
        &commit,
    )?;
    write(root, &line)?;
    writeln!(
        out,
        "status {} {} {class}: {} invocations, {} distinct, {} discrepancies ({} distinct, {} re-asked), {} of {} chunks, {}; wrote {BATCH_STATUS}",
        line.function,
        line.batch,
        line.invocations,
        line.distinct,
        line.discrepancies,
        line.distinct_discrepancies,
        line.reasked,
        line.chunks_captured,
        line.chunks_total,
        line.state()
    )
    .map_err(|error| error.to_string())
}

pub(super) struct ChangedCall {
    pub index: u64,
    pub before: ValueToken,
    pub after: ValueToken,
}

pub(super) struct AskChanged {
    visit: ExcelVisit,
    _lock: fs::File,
    readings: fs::File,
    checked: u64,
    paired: [u64; 3],
    estimated_seconds: f64,
}

impl AskChanged {
    pub(super) fn new(
        batch: &Batch,
        call_index: usize,
        dir: &Path,
        endpoint: Option<&Path>,
    ) -> Result<Self, String> {
        let call = &batch.calls[call_index];
        let dir = evidence_dir(dir)?;
        let lock = lock_runner(&dir)?;
        let commit = run_output(Command::new("git").args(["rev-parse", "HEAD"]))?
            .trim()
            .to_owned();
        let visit = ExcelVisit {
            client: connect_client(endpoint)?,
            log: fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(dir.join("runs.jsonl"))
                .map_err(|error| error.to_string())?,
            run_id: call.run_id.clone(),
            commit,
            budget: EXCEL_VISIT_SECONDS as f64,
            used: 0.0,
            key: Manifest::load(&dir.join(format!("{}.manifest", call.run_id)), batch.len())?.key,
            cost: None,
            priority: Priority::Bulk,
        };
        let readings = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join("diff-answers.jsonl"))
            .map_err(|error| error.to_string())?;
        Ok(Self {
            visit,
            _lock: lock,
            readings,
            checked: 0,
            paired: [0; 3],
            estimated_seconds: 2.0,
        })
    }

    pub(super) fn ask(
        &mut self,
        batch: &Batch,
        call: usize,
        changed: &[ChangedCall],
    ) -> Result<(), String> {
        let function = &batch.calls[call].function;
        for items in changed.chunks(1_024) {
            if self.estimated_seconds >= self.visit.remaining() {
                break;
            }
            let rows = items
                .iter()
                .map(|row| {
                    batch
                        .at(row.index, call)?
                        .iter()
                        .map(numeric_arg)
                        .collect::<Result<_, _>>()
                })
                .collect::<Result<Vec<_>, _>>()?;
            let indices = items.iter().map(|row| row.index).collect::<Vec<_>>();
            let (answers, duration) =
                self.visit
                    .ask(function, rows, Order::Any, json!({"diff_indices":indices}))?;
            self.estimated_seconds = self.estimated_seconds.max(duration);
            for (row, excel) in items.iter().zip(answers) {
                let classification = if excel == row.before {
                    self.paired[0] += 1;
                    "before"
                } else if excel == row.after {
                    self.paired[1] += 1;
                    "after"
                } else {
                    self.paired[2] += 1;
                    "neither"
                };
                self.checked += 1;
                let args = batch
                    .at(row.index, call)?
                    .iter()
                    .map(|arg| ValueToken::from_generator_arg(arg).1.encode())
                    .collect::<Vec<_>>();
                let record = json!({
                    "run_id":self.visit.run_id, "function":function, "index":row.index, "args":args,
                    "excel_key":self.visit.key, "excel":excel.encode(),
                    "before":row.before.encode(), "after":row.after.encode(), "excel_matches":classification
                });
                writeln!(self.readings, "{record}").map_err(|error| error.to_string())?;
            }
            self.readings
                .sync_data()
                .map_err(|error| error.to_string())?;
        }
        Ok(())
    }

    pub(super) fn summarize(&self, total: u64, out: &mut impl Write) -> Result<(), String> {
        let [before, after, neither] = self.paired;
        writeln!(
            out,
            "Excel asked={}/{total} before={before} after={after} neither={neither} seconds={:.3}",
            self.checked, self.visit.used
        )
        .map_err(|error| error.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use touchstone_client::AnswerPiece;

    fn environment() -> Value {
        json!({
            "engine":"excel", "file_version":"16.0.20625.20142", "machine":"x86-64",
            "cpu_id":"AMD64 Family 23 Model 96", "os":"Windows",
            "compatibility_version":2, "precision_as_displayed":false, "calculation":-4135,
            "iteration":false, "max_iterations":100, "max_change":"3f50624dd2f1a9fc",
            "date1904":false, "use_system_separators":false, "decimal_separator":".",
            "thousands_separator":",", "addins_open":[], "addins_installed":["b", "a"]
        })
    }

    #[test]
    fn full_key_requires_observed_settings_and_normalizes_addin_sets() {
        let mut env = environment();
        let key = excel_key(&env).unwrap();
        assert_eq!(
            key,
            "f1f585598f4b89809a6ab70a3f4f114827275076e34e9f0f1a8fd31b033a5a37"
        );
        env["addins_installed"] = json!(["a", "b", "b"]);
        assert_eq!(excel_key(&env).unwrap(), key);
        env["mt_calc"] = json!("off");
        assert_eq!(excel_key(&env).unwrap(), key);
        env["user_culture"] = json!("en-ZA");
        assert_ne!(excel_key(&env).unwrap(), key);
        env.as_object_mut().unwrap().remove("user_culture");
        env["addins_open"] = Value::Null;
        assert_ne!(excel_key(&env).unwrap(), key);
        let null_key = excel_key(&env).unwrap();
        env.as_object_mut().unwrap().remove("addins_open");
        let unobserved = excel_key(&env).unwrap();
        assert_ne!(unobserved, key);
        assert_ne!(unobserved, null_key);
    }

    fn serial_reply(env: Value) -> Reply {
        Reply {
            request_id: "r1".into(),
            pieces: vec![AnswerPiece {
                sequence: Some(0),
                worker: Some("w3".into()),
                batch: Some(7),
                env_id: Some("e1".into()),
                order: Some(Order::Serial),
                calls: 1,
            }],
            rows: vec![Answer::Error("#NUM!".into())],
            inputs: Some(vec![vec![Answer::Number(1.0f64.to_bits())]]),
            env_id: Some("e1".into()),
            env: Some(env.clone()),
            env_by_row: vec![Some("e1".into())],
            envs: BTreeMap::from([("e1".into(), env)]),
            worker_calls: BTreeMap::from([("w3".into(), 1)]),
            seconds: 0.1,
        }
    }

    #[test]
    fn capture_rejects_incomplete_receipts_and_different_echoes_or_settings() {
        let rows = vec![vec![Arg::number(1.0)]];
        let mut reply = serial_reply(environment());
        let (key, answers) = check_reply(&reply, &rows, Order::Serial, None).unwrap();
        assert_eq!(answers, [ValueToken::from_excel_error("#NUM!")]);
        reply.inputs.as_mut().unwrap()[0][0] = Answer::Number(0);
        assert!(check_reply(&reply, &rows, Order::Serial, Some(&key)).is_err());
        reply.inputs.as_mut().unwrap()[0][0] = Answer::Number(1.0f64.to_bits());
        reply.envs.get_mut("e1").unwrap()["decimal_separator"] = json!(",");
        assert!(check_reply(&reply, &rows, Order::Serial, Some(&key)).is_err());
        reply.envs.get_mut("e1").unwrap()["decimal_separator"] = json!(".");
        reply.pieces[0].batch = None;
        assert!(check_reply(&reply, &rows, Order::Serial, Some(&key)).is_err());
    }

    #[test]
    fn resuming_retains_the_completed_chunk_and_keeps_matching_readings_out() {
        let dir = ScratchDir::new(&std::env::temp_dir()).unwrap();
        let path = dir.0.join("capture.manifest");
        let key = excel_key(&environment()).unwrap();
        let arg_digest = "c".repeat(64);
        let mut manifest = Manifest::empty();
        let first = vec![ValueToken::Number(1); CHUNK_ROWS as usize];
        manifest
            .add_chunk(0, &key, &arg_digest, &first, &first)
            .unwrap();
        manifest.save(&path).unwrap();
        let completed = fs::read_to_string(&path).unwrap();
        let mut resumed = Manifest::load(&path, CHUNK_ROWS + 1).unwrap();
        let last = [ValueToken::from_excel_error("#NUM!")];
        assert!(
            resumed
                .add_chunk(1, &"d".repeat(64), &arg_digest, &last, &last)
                .is_err()
        );
        assert_eq!(fs::read_to_string(&path).unwrap(), completed);
        assert!(resumed.add_chunk(1, &key, &arg_digest, &last, &[]).is_err());
        resumed
            .add_chunk(1, &key, &arg_digest, &last, &last)
            .unwrap();
        resumed.save(&path).unwrap();
        let finished = fs::read_to_string(&path).unwrap();
        assert!(finished.starts_with(&completed));
        assert!(!finished.contains("listed "));
        let resumed = Manifest::load(&path, CHUNK_ROWS + 1).unwrap();
        assert_eq!(
            resumed.chunks[&0].verify(&arg_digest, &first).unwrap(),
            (0, 0)
        );
        assert_eq!(
            resumed.chunks[&1].verify(&arg_digest, &last).unwrap(),
            (0, 1)
        );
    }

    #[test]
    fn manifest_cannot_credit_partial_or_forged_rows() {
        let root = ScratchDir::new(&std::env::temp_dir()).unwrap();
        let path = root.0.join("capture.manifest");
        let key = excel_key(&environment()).unwrap();
        let arg_digest = "a".repeat(64);
        let engine = vec![ValueToken::Number(1), ValueToken::Number(3)];
        let excel = vec![ValueToken::Number(1), ValueToken::Number(2)];
        let mut manifest = Manifest::empty();
        manifest
            .add_chunk(0, &key, &arg_digest, &engine, &excel)
            .unwrap();
        manifest.save(&path).unwrap();
        let read = Manifest::load(&path, 2).unwrap();
        assert_eq!(read.chunks[&0].listed.len(), 1);
        assert_eq!(
            read.chunks[&0].verify(&arg_digest, &engine).unwrap(),
            (1, 0)
        );
        assert!(read.chunks[&0].verify(&"b".repeat(64), &engine).is_err());
        let mut forged = Manifest::load(&path, 2).unwrap();
        forged
            .chunks
            .get_mut(&0)
            .unwrap()
            .listed
            .get_mut(&1)
            .unwrap()
            .token = ValueToken::Number(4);
        assert!(forged.chunks[&0].verify(&arg_digest, &engine).is_err());
        fs::write(&path, "manifest dnacalc-batch-manifest/1\nexcel ").unwrap();
        assert!(Manifest::load(&path, 2).is_err());
    }
}
